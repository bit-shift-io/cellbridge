import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/widgets.dart';

import 'bridge.dart';

/// Runs a command; returns its exit code and output. Injectable for tests.
typedef CommandRunner =
    Future<ProcessResult> Function(String executable, List<String> arguments);

/// Reads a file's text, or null when it does not exist. Injectable for tests.
typedef TextReader = Future<String?> Function(String path);

Future<ProcessResult> _run(String executable, List<String> arguments) =>
    Process.run(executable, arguments);

Future<String?> _read(String path) async {
  final file = File(path);
  try {
    return await file.readAsString();
  } on FileSystemException {
    return null;
  }
}

/// The bridge on a Linux phone: the system service `cellbridge-linux@USER`
/// (linux/ in this repository) does the work in the kernel. This is a cached
/// view of it, as [AndroidBridgeApi] is of the Android service.
///
/// [start] writes the configuration where the service reads it, marks the
/// bridge as on for the next login, and starts the service; polkit lets the
/// user start and stop their own instance. The service reports through
/// `/run/cellbridge/status.json`.
class LinuxBridgeApi extends ChangeNotifier implements BridgeApi {
  LinuxBridgeApi({
    String? user,
    String? configDir,
    this.statusPath = '/run/cellbridge/status.json',
    this.run = _run,
    this.read = _read,
    DateTime Function()? now,
  }) : user = user ?? Platform.environment['USER'] ?? '',
       configDir =
           configDir ??
           '${Platform.environment['XDG_CONFIG_HOME'] ?? '${Platform.environment['HOME']}/.config'}/cellbridge',
       _now = now ?? DateTime.now;

  final String user;
  final String configDir;
  final String statusPath;
  final CommandRunner run;
  final TextReader read;
  final DateTime Function() _now;

  /// The service writes its status every two seconds; one this old means it
  /// is not running.
  static const stale = Duration(seconds: 10);

  String get unit => 'cellbridge-linux@$user.service';

  BridgeStatus _status = const BridgeStatus(state: BridgeState.idle);
  Stats _stats = _zero;
  String egress = '';
  ({BigInt rx, BigInt tx, DateTime at})? _last;
  Timer? _timer;
  bool _refreshing = false;
  bool _disposed = false;

  static final _zero = Stats(
    txBytes: BigInt.zero,
    rxBytes: BigInt.zero,
    activeFlows: BigInt.zero,
    txBytesPerSec: BigInt.zero,
    rxBytesPerSec: BigInt.zero,
  );

  Future<void> initialize() async {
    await refresh();
    _timer = Timer.periodic(
      const Duration(seconds: 1),
      (_) => unawaited(refresh()),
    );
  }

  /// Reads the service's status file.
  Future<void> refresh() async {
    if (_refreshing || _disposed) return;
    _refreshing = true;
    try {
      _apply(await read(statusPath));
    } finally {
      _refreshing = false;
      if (!_disposed) notifyListeners();
    }
  }

  void _apply(String? text) {
    Map<String, dynamic>? s;
    try {
      if (text != null) s = jsonDecode(text) as Map<String, dynamic>;
    } on FormatException {
      s = null;
    }
    final time = s?['time'];
    final now = _now();
    if (s == null ||
        time is! int ||
        now.difference(DateTime.fromMillisecondsSinceEpoch(time * 1000)) >
            stale) {
      _status = const BridgeStatus(state: BridgeState.idle);
      _stats = _zero;
      _last = null;
      egress = '';
      return;
    }
    final error = s['error'] as String?;
    _status = BridgeStatus(
      state: switch (s['state']) {
        'connected' => BridgeState.connected,
        'error' => BridgeState.error,
        _ => BridgeState.connecting,
      },
      error: error == null || error.isEmpty ? null : error,
    );
    egress = s['egress'] as String? ?? '';
    final rx = BigInt.from(s['rxBytes'] as int? ?? 0);
    final tx = BigInt.from(s['txBytes'] as int? ?? 0);
    var rxRate = BigInt.zero, txRate = BigInt.zero;
    final last = _last;
    if (last != null && rx >= last.rx && tx >= last.tx) {
      final ms = now.difference(last.at).inMilliseconds;
      if (ms > 0) {
        rxRate = (rx - last.rx) * BigInt.from(1000) ~/ BigInt.from(ms);
        txRate = (tx - last.tx) * BigInt.from(1000) ~/ BigInt.from(ms);
      }
    }
    if (last == null || rx != last.rx || tx != last.tx) {
      _last = (rx: rx, tx: tx, at: now);
    }
    // The tunnel's counters: what the router sent is the uplink.
    _stats = Stats(
      txBytes: rx,
      rxBytes: tx,
      activeFlows: BigInt.zero,
      txBytesPerSec: rxRate,
      rxBytesPerSec: txRate,
    );
  }

  /// The configuration as the service reads it: a flat JSON object.
  static String encodeConfig(BridgeConfig config) => jsonEncode({
    'address': config.address,
    'peerPublicKey': config.peerPublicKey,
    'presharedKey': config.presharedKey ?? '',
    'endpoint': config.endpoint,
    'mtu': config.mtu,
    'privateKey': config.privateKey,
  });

  @override
  Future<void> start(BridgeConfig config) async {
    final dir = Directory(configDir);
    await dir.create(recursive: true);
    final file = File('$configDir/phone.conf');
    // Owner-only before the private key is written into it.
    await file.writeAsString('');
    await run('chmod', ['600', file.path]);
    await file.writeAsString('${encodeConfig(config)}\n', flush: true);
    await File('$configDir/enabled').writeAsString('');
    await _systemctl('restart');
  }

  @override
  Future<void> stop() async {
    final enabled = File('$configDir/enabled');
    if (await enabled.exists()) await enabled.delete();
    await _systemctl('stop');
  }

  Future<void> _systemctl(String verb) async {
    final result = await run('systemctl', [verb, unit]);
    if (result.exitCode != 0) {
      throw StateError(
        'systemctl $verb $unit failed: ${'${result.stderr}'.trim()}',
      );
    }
    await refresh();
  }

  @override
  BridgeStatus status() => _status;

  @override
  Stats stats() => _stats;

  @override
  void dispose() {
    _disposed = true;
    _timer?.cancel();
    super.dispose();
  }
}
