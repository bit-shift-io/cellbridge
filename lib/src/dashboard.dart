import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import 'bridge.dart';
import 'format.dart';
import 'rust/api.dart' as rust;
import 'rust/error_help.dart';

Future<ErrorHelp> _coreExplain(String? raw) => rust.explainBridgeError(raw: raw);

/// The bridge dashboard: lifecycle toggle, live counters and the last error.
///
/// The widget deliberately does not know where the configuration comes from;
/// [config] supplies it at connect time so the settings store can be wired in
/// without touching the UI.
class Dashboard extends StatefulWidget {
  const Dashboard({
    super.key,
    required this.config,
    this.actions = const [],
    this.pollInterval = const Duration(milliseconds: 500),
    this.explain = _coreExplain,
    this.onAction,
    this.notConfigured,
  });

  /// Plain-words help for an error. The Rust core decides the wording.
  final Future<ErrorHelp> Function(String? raw) explain;

  /// Handles an action the help offers (for example `openWifiSettings`).
  /// With none, action buttons are not shown.
  final Future<void> Function(String action)? onAction;

  /// Shown instead of the status card while nothing is saved and the bridge is idle.
  final Widget? notConfigured;

  /// Returns the configuration to start with, or `null` when none is saved.
  final BridgeConfig? Function() config;

  /// Optional app-bar actions (diagnostics, configuration).
  final List<Widget> actions;

  /// How often to read status and stats while the bridge is not idle.
  final Duration pollInterval;

  @override
  State<Dashboard> createState() => _DashboardState();
}

class _DashboardState extends State<Dashboard> with WidgetsBindingObserver {
  BridgeStatus _status = const BridgeStatus(state: BridgeState.idle);
  Stats _stats = Stats(
    txBytes: BigInt.zero,
    rxBytes: BigInt.zero,
    activeFlows: BigInt.zero,
    txBytesPerSec: BigInt.zero,
    rxBytesPerSec: BigInt.zero,
  );

  Timer? _pollTimer;
  Listenable? _serviceUpdates;
  bool _busy = false;
  String? _actionError;

  bool _tickerVisible = true;
  bool _appVisible = true;
  ValueListenable<TickerModeData>? _tickerMode;

  bool get _visible => _tickerVisible && _appVisible;

  /// A thrown start/stop error, unless the bridge itself reported one.
  String? get _errorText => _status.error ?? _actionError;

  bool get _isOn =>
      _status.state == BridgeState.connected ||
      _status.state == BridgeState.error;

  bool get _canToggle => !_busy && _status.state != BridgeState.connecting;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    _status = bridgeApi.status();
    _stats = bridgeApi.stats();
    final api = bridgeApi;
    if (api is Listenable) {
      _serviceUpdates = api as Listenable;
      _serviceUpdates!.addListener(_onServiceUpdate);
    }
    _syncPolling();
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final notifier = TickerMode.getValuesNotifier(context);
    if (!identical(notifier, _tickerMode)) {
      _tickerMode?.removeListener(_onTickerVisibilityChanged);
      _tickerMode = notifier;
      _tickerMode!.addListener(_onTickerVisibilityChanged);
      _tickerVisible = notifier.value.enabled;
      _syncPolling();
    }
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _appVisible = state == AppLifecycleState.resumed;
    _syncPolling();
  }

  void _onTickerVisibilityChanged() {
    final visible = _tickerMode?.value.enabled ?? true;
    if (visible == _tickerVisible) {
      return;
    }
    _tickerVisible = visible;
    _syncPolling();
  }

  @override
  void dispose() {
    _serviceUpdates?.removeListener(_onServiceUpdate);
    _pollTimer?.cancel();
    _tickerMode?.removeListener(_onTickerVisibilityChanged);
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  void _onServiceUpdate() {
    if (!mounted) return;
    setState(_readNow);
    _syncPolling();
  }

  /// Keeps the timer running only while visible and not idle.
  void _syncPolling() {
    final shouldPoll = _visible && _status.state != BridgeState.idle;
    if (!shouldPoll) {
      _pollTimer?.cancel();
      _pollTimer = null;
      return;
    }
    _pollTimer ??= Timer.periodic(widget.pollInterval, (_) => _poll());
  }

  void _poll() {
    if (!mounted) {
      return;
    }
    final nextStatus = bridgeApi.status();
    final nextStats = bridgeApi.stats();
    final changed = nextStatus != _status || nextStats != _stats;
    if (changed) {
      setState(() {
        _status = nextStatus;
        _stats = nextStats;
      });
    }
    if (nextStatus.state == BridgeState.idle) {
      _syncPolling();
    }
  }

  void _readNow() {
    _status = bridgeApi.status();
    _stats = bridgeApi.stats();
  }

  Future<void> _toggle() async {
    if (_isOn) {
      await _stop();
    } else {
      await _start();
    }
  }

  Future<void> _start() async {
    final config = widget.config();
    if (config == null) {
      setState(() {
        _actionError = 'No configuration saved yet.';
      });
      return;
    }

    setState(() {
      _busy = true;
      _actionError = null;
    });

    try {
      final starting = bridgeApi.start(config);
      // The backend flips to Connecting synchronously, so show that state
      // while the start call is still in flight.
      setState(_readNow);
      _syncPolling();
      await starting;
      if (!mounted) {
        return;
      }
      setState(() {
        _busy = false;
        _readNow();
      });
      _syncPolling();
    } catch (error) {
      if (!mounted) {
        return;
      }
      setState(() {
        _busy = false;
        _actionError = 'Could not connect: $error';
      });
    }
  }

  Future<void> _stop() async {
    setState(() {
      _busy = true;
      _actionError = null;
    });

    try {
      await bridgeApi.stop();
      if (!mounted) {
        return;
      }
      setState(() {
        _busy = false;
        _readNow();
      });
      _syncPolling();
    } catch (error) {
      if (!mounted) {
        return;
      }
      setState(() {
        _busy = false;
        _actionError = 'Could not disconnect: $error';
      });
    }
  }

  String? _helpFor;
  Future<ErrorHelp>? _helpFuture;

  /// One lookup per distinct error text, not one per rebuild.
  Future<ErrorHelp> _help(String? raw) {
    if (_helpFuture == null || _helpFor != raw) {
      _helpFor = raw;
      _helpFuture = widget.explain(raw);
    }
    return _helpFuture!;
  }

  String get _stateLabel => switch (_status.state) {
    BridgeState.idle => 'Idle',
    BridgeState.connecting => 'Connecting',
    BridgeState.connected => 'Connected',
    BridgeState.error => 'Needs attention',
  };

  Widget _errorBlock(String raw) => FutureBuilder<ErrorHelp>(
    future: _help(raw),
    builder: (context, snapshot) {
      final scheme = Theme.of(context).colorScheme;
      final help = snapshot.data;
      final style = TextStyle(color: scheme.onErrorContainer);
      return Container(
        margin: const EdgeInsets.fromLTRB(16, 0, 16, 8),
        padding: const EdgeInsets.all(12),
        decoration: BoxDecoration(color: scheme.errorContainer, borderRadius: BorderRadius.circular(8)),
        child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
          if (help != null) ...[
            Text(help.headline, key: const Key('error-headline'),
                style: style.copyWith(fontWeight: FontWeight.bold)),
            const SizedBox(height: 4),
            Text(help.fix, key: const Key('error-fix'), style: style),
            if (help.action != null && widget.onAction != null)
              TextButton(
                key: const Key('error-action'),
                onPressed: () => widget.onAction!(help.action!),
                child: Text(switch (help.action) {
                  'openWifiSettings' => 'Open Wi-Fi settings',
                  _ => 'Fix this',
                }),
              ),
            const SizedBox(height: 4),
          ],
          Text(raw, key: const Key('last-error'),
              style: style.copyWith(fontSize: 12)),
        ]),
      );
    },
  );

  @override
  Widget build(BuildContext context) {
    final errorText = _errorText;
    final showGetStarted = widget.notConfigured != null &&
        widget.config() == null &&
        _status.state == BridgeState.idle;
    return Scaffold(
      appBar: AppBar(title: const Text('CellBridge'), actions: widget.actions),
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: SingleChildScrollView(
          child: showGetStarted
              ? widget.notConfigured!
              : Card(
                  key: const Key('home-card'),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      ListTile(
                        leading: Icon(_isOn ? Icons.vpn_lock : Icons.vpn_lock_outlined),
                        title: Text(
                          _stateLabel,
                          key: const Key('status-text'),
                          style: Theme.of(context).textTheme.titleLarge,
                        ),
                      ),
                      if (errorText != null) _errorBlock(errorText),
                      const Divider(height: 1),
                      _StatRow(label: 'Download', value: formatBytes(_stats.rxBytes), valueKey: 'bytes-download'),
                      const Divider(height: 1),
                      _StatRow(label: 'Upload', value: formatBytes(_stats.txBytes), valueKey: 'bytes-upload'),
                      const Divider(height: 1),
                      _StatRow(label: 'Down', value: '${formatMbps(_stats.rxBytesPerSec)} Mbps', valueKey: 'speed-down'),
                      const Divider(height: 1),
                      _StatRow(label: 'Up', value: '${formatMbps(_stats.txBytesPerSec)} Mbps', valueKey: 'speed-up'),
                      const Divider(height: 1),
                      _StatRow(label: 'Active flows', value: '${_stats.activeFlows}', valueKey: 'active-flows'),
                      Padding(
                        padding: const EdgeInsets.all(16),
                        child: FilledButton.icon(
                          key: const Key('connect-toggle'),
                          onPressed: _canToggle ? _toggle : null,
                          icon: Icon(_isOn ? Icons.link_off : Icons.link),
                          label: Text(_isOn ? 'Disconnect' : 'Connect'),
                        ),
                      ),
                    ],
                  ),
                ),
        ),
      ),
    );
  }
}

class _StatRow extends StatelessWidget {
  const _StatRow({
    required this.label,
    required this.value,
    required this.valueKey,
  });

  final String label;
  final String value;
  final String valueKey;

  @override
  Widget build(BuildContext context) {
    return ListTile(
      title: Text(label),
      trailing: Text(
        value,
        key: Key(valueKey),
        style: Theme.of(context).textTheme.titleMedium,
      ),
    );
  }
}
