import 'package:flutter/material.dart';

import 'settings_store.dart';

/// Which Wi-Fi networks count as home, and the permission needed to read their
/// names. Saves on its own; it never touches the WireGuard configuration.
class HomeWifiScreen extends StatefulWidget {
  const HomeWifiScreen({
    super.key,
    required this.store,
    this.requestPermissions,
    this.permissionStatus,
    this.openAppSettings,
  });

  final SettingsStore store;

  /// Android only. Null (Linux) hides the permission block.
  final Future<void> Function()? requestPermissions;

  /// `ready` when names can be read; otherwise what is missing.
  final Future<String> Function()? permissionStatus;
  final Future<void> Function()? openAppSettings;

  @override
  State<HomeWifiScreen> createState() => _HomeWifiScreenState();
}

class _HomeWifiScreenState extends State<HomeWifiScreen> {
  final _names = TextEditingController();
  bool _loaded = false;
  bool _saving = false;
  String? _status;

  @override
  void initState() {
    super.initState();
    _load();
    _readStatus();
  }

  @override
  void dispose() {
    _names.dispose();
    super.dispose();
  }

  Future<void> _load() async {
    try {
      final patterns = await widget.store.loadHomeWifiPatterns();
      if (mounted) setState(() { _names.text = patterns; _loaded = true; });
    } catch (_) {
      if (mounted) _message('Could not load home Wi-Fi names.');
    }
  }

  Future<void> _readStatus() async {
    final read = widget.permissionStatus;
    if (read == null) return;
    try {
      final status = await read();
      if (mounted) setState(() => _status = status);
    } catch (_) {}
  }

  void _message(String text) => ScaffoldMessenger.maybeOf(context)
    ?..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(text)));

  Future<void> _save() async {
    setState(() => _saving = true);
    try {
      await widget.store.saveHomeWifiPatterns(_names.text);
      if (mounted) Navigator.of(context).maybePop();
    } catch (_) {
      if (mounted) {
        setState(() => _saving = false);
        _message('Could not save home Wi-Fi names.');
      }
    }
  }

  @override
  Widget build(BuildContext context) {
    final missing = _status != null && _status != 'ready';
    return Scaffold(
      appBar: AppBar(title: const Text('Home Wi-Fi')),
      body: SingleChildScrollView(
        padding: const EdgeInsets.all(16),
        child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          TextFormField(
            key: const Key('home-wifi-names'),
            controller: _names,
            enabled: _loaded,
            autocorrect: false,
            decoration: const InputDecoration(
              labelText: 'Home Wi-Fi names',
              helperText: 'Comma-separated names; * matches any characters.\nExample: spud*, cabin. Blank allows no networks.',
              helperMaxLines: 3,
            ),
          ),
          if (widget.requestPermissions != null) ...[
            const SizedBox(height: 16),
            const Text('Android requires location permission and Location enabled to read Wi-Fi names. Choose precise location and “Allow all the time” for automatic reconnection. No GPS tracking.'),
            TextButton(
              key: const Key('home-wifi-permission'),
              onPressed: () async { await widget.requestPermissions!(); await _readStatus(); },
              child: const Text('Allow home Wi-Fi detection'),
            ),
            if (missing) ...[
              Text(_status!),
              if (widget.openAppSettings != null)
                TextButton(
                  key: const Key('home-wifi-app-settings'),
                  onPressed: widget.openAppSettings,
                  child: const Text('Open app settings'),
                ),
            ],
          ],
        ]),
      ),
      bottomNavigationBar: SafeArea(
        child: Padding(
          padding: const EdgeInsets.fromLTRB(16, 8, 16, 16),
          child: FilledButton(
            key: const Key('home-wifi-save'),
            onPressed: _loaded && !_saving ? _save : null,
            child: const Text('Save'),
          ),
        ),
      ),
    );
  }
}
