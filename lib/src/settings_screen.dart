import 'package:flutter/material.dart';

/// The short settings list. It only lays out rows; the caller decides what each
/// one opens.
class SettingsScreen extends StatelessWidget {
  const SettingsScreen({
    super.key,
    required this.routerSummary,
    required this.onRouter,
    required this.onHomeWifi,
    required this.onAdvanced,
    this.onDiagnostics,
  });

  /// One line about the router, or "Not set up".
  final String routerSummary;
  final Future<void> Function() onRouter;
  final VoidCallback onHomeWifi;
  final VoidCallback onAdvanced;

  /// Null hides the Diagnostics row (it is Android-only).
  final VoidCallback? onDiagnostics;

  @override
  Widget build(BuildContext context) {
    Widget row(String key, IconData icon, String title, String subtitle, VoidCallback onTap) => ListTile(
      key: Key(key), leading: Icon(icon), title: Text(title), subtitle: Text(subtitle),
      trailing: const Icon(Icons.chevron_right), onTap: onTap);
    return Scaffold(
      appBar: AppBar(title: const Text('Settings')),
      body: ListView(children: [
        row('settings-router', Icons.router_outlined, 'Router', routerSummary, () => onRouter()),
        row('settings-home-wifi', Icons.wifi, 'Home Wi-Fi', 'Which networks count as home', onHomeWifi),
        row('settings-advanced', Icons.tune, 'Advanced', 'Keys, endpoint, QR, connection test', onAdvanced),
        if (onDiagnostics != null)
          row('settings-diagnostics', Icons.monitor_heart_outlined, 'Diagnostics', 'For troubleshooting', onDiagnostics!),
      ]),
    );
  }
}
