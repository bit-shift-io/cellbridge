import 'package:flutter/material.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'src/bridge.dart' as bridge;
import 'src/config_screen.dart';
import 'src/dashboard.dart';
import 'src/settings_store.dart';
import 'src/android_bridge.dart';
import 'src/linux_bridge.dart';
import 'src/diagnostics_screen.dart';
import 'src/paste_setup_dialog.dart';
import 'src/qr_scan_screen.dart';
import 'src/router_setup_api.dart';
import 'src/router_setup_screen.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();

  bridge.BridgeConfig? config;

  // Keys are derived in Rust on both systems.
  await bridge.initBridge();
  if (defaultTargetPlatform == TargetPlatform.android) {
    final api = AndroidBridgeApi();
    await api.initialize();
    bridge.bridgeApi = api;
  } else if (defaultTargetPlatform == TargetPlatform.linux) {
    // A Linux phone: the kernel bridge in linux/ does the work.
    final api = LinuxBridgeApi();
    await api.initialize();
    bridge.bridgeApi = api;
  }
  final store = SettingsStore(backend: createSettingsBackend());
  try {
    config = await store.load();
  } catch (error) {
    // Surface it and start with no configuration rather than pretending an
    // unencrypted store exists.
    debugPrint('Could not load saved settings (${error.runtimeType}).');
  }

  runApp(CellBridgeApp(store: store, initialConfig: config));
}

class CellBridgeApp extends StatefulWidget {
  const CellBridgeApp({super.key, this.store, this.initialConfig});

  /// The settings store behind the config screen. `null` in tests that only
  /// exercise the dashboard.
  final SettingsStore? store;

  /// The configuration loaded at startup, if any.
  final bridge.BridgeConfig? initialConfig;

  @override
  State<CellBridgeApp> createState() => _CellBridgeAppState();
}

class _CellBridgeAppState extends State<CellBridgeApp> {
  /// Pushes routes through the [MaterialApp]'s Navigator.
  ///
  /// This state builds the `MaterialApp`, so its own `context` sits *above*
  /// the Navigator: `Navigator.of(context)` here throws "does not include a
  /// Navigator". The key gives the app-level state a handle on the Navigator
  /// it created without relying on that context.
  final _navigatorKey = GlobalKey<NavigatorState>();

  bridge.BridgeConfig? _config;

  /// Guards the one-shot first-launch auto-open so a rebuild can never stack a
  /// second config screen.
  bool _autoOpened = false;

  @override
  void initState() {
    super.initState();
    _config = widget.initialConfig;
    // On first launch with nothing saved, open the config screen so the
    // dashboard's "no configuration" path guides the user instead of
    // dead-ending.
    if (widget.store != null && _config == null) {
      WidgetsBinding.instance.addPostFrameCallback((_) => _autoOpenConfig());
    }
  }

  /// Opens the config screen on first launch, but never twice and never on top
  /// of a route the user already opened.
  Future<void> _autoOpenConfig() async {
    if (_autoOpened) {
      return;
    }
    _autoOpened = true;
    final navigator = _navigatorKey.currentState;
    // `canPop` is true once anything has been pushed on top of the dashboard,
    // so a user who navigated during startup is not fought.
    if (navigator == null || navigator.canPop()) {
      return;
    }
    await _openConfig();
  }

  Future<void> _openConfig() async {
    final store = widget.store;
    final navigator = _navigatorKey.currentState;
    if (store == null || navigator == null) {
      return;
    }
    await navigator.push<void>(
      MaterialPageRoute(
        builder: (_) => ConfigScreen(
          store: store,
          initialConfig: _config,
          requestWifiPermissions: bridge.bridgeApi is AndroidBridgeApi
              ? (bridge.bridgeApi as AndroidBridgeApi).requestWifiPermissions
              : null,
          setupRouter: defaultTargetPlatform == TargetPlatform.android ||
                  defaultTargetPlatform == TargetPlatform.linux
              ? (context, privateKey) => Navigator.of(context).push<bridge.BridgeConfig>(
                  MaterialPageRoute(builder: (_) => RouterSetupScreen(
                    store: store, existingPrivateKey: privateKey,
                    api: defaultTargetPlatform == TargetPlatform.linux
                        ? LinuxRouterSetupApi()
                        : const AndroidRouterSetupApi(),
                    bridgeRunning: () => bridge.bridgeApi.status().state != bridge.BridgeState.idle,
                  )))
              : null,
          testConnection: defaultTargetPlatform == TargetPlatform.android
              ? (config) =>
                    const MethodChannel('dev.cellbridge/bridge')
                        .invokeMethod<void>('testConnection', {
                          'privateKey': config.privateKey,
                          'address': config.address,
                          'peerPublicKey': config.peerPublicKey,
                          'endpoint': config.endpoint,
                          'mtu': config.mtu,
                          'presharedKey': config.presharedKey,
                        })
              : null,
          scanSetupQr: switch (defaultTargetPlatform) {
            TargetPlatform.android => (context) => Navigator.of(context).push<String>(
              MaterialPageRoute(builder: (_) => const QrScanScreen()),
            ),
            TargetPlatform.linux => pasteSetupPayload,
            _ => null,
          },
          pasteSetup: defaultTargetPlatform == TargetPlatform.linux,
          bridgeRunning: () =>
              bridge.bridgeApi.status().state != bridge.BridgeState.idle,
          onSaved: (config) {
            if (mounted) {
              setState(() => _config = config);
            }
          },
        ),
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'CellBridge',
      navigatorKey: _navigatorKey,
      theme: ThemeData(
        colorSchemeSeed: Colors.teal,
        brightness: Brightness.dark,
        useMaterial3: true,
      ),
      themeMode: ThemeMode.dark,
      home: Dashboard(
        config: () => _config,
        actions: [
          if (bridge.bridgeApi case final AndroidBridgeApi api)
            IconButton(
              tooltip: 'Diagnostics',
              icon: const Icon(Icons.monitor_heart_outlined),
              onPressed: () => _navigatorKey.currentState?.push<void>(
                MaterialPageRoute(builder: (_) => DiagnosticsScreen(api: api)),
              ),
            ),
          if (widget.store != null)
            IconButton(
              key: const Key('open-config'),
              tooltip: 'Configuration',
              icon: const Icon(Icons.settings_outlined),
              onPressed: _openConfig,
            ),
        ],
      ),
    );
  }
}
