import 'package:flutter/material.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'src/bridge.dart' as bridge;
import 'src/config_screen.dart';
import 'src/dashboard.dart';
import 'src/get_started.dart';
import 'src/home_wifi_screen.dart';
import 'src/settings_screen.dart';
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
  const CellBridgeApp({super.key, this.store, this.initialConfig, this.ensureAccess, this.routerSetup});

  /// The settings store behind the config screen. `null` in tests that only
  /// exercise the dashboard.
  final SettingsStore? store;

  /// The configuration loaded at startup, if any.
  final bridge.BridgeConfig? initialConfig;

  /// Whether setup may start (Wi-Fi permission). Defaults to the platform's own
  /// check; tests replace it.
  final Future<bool> Function()? ensureAccess;

  /// Runs router setup and returns the saved config, or null when cancelled.
  /// Defaults to the real setup screen; tests replace it.
  final Future<bridge.BridgeConfig?> Function(BuildContext context, String? privateKey)? routerSetup;

  @override
  State<CellBridgeApp> createState() => _CellBridgeAppState();
}

class _CellBridgeAppState extends State<CellBridgeApp> {
  /// Pushes routes through the [MaterialApp]'s Navigator. This state builds the
  /// `MaterialApp`, so its own `context` sits above the Navigator; the key gives
  /// it a handle on the Navigator it created.
  final _navigatorKey = GlobalKey<NavigatorState>();

  bridge.BridgeConfig? _config;

  @override
  void initState() {
    super.initState();
    _config = widget.initialConfig;
  }

  AndroidBridgeApi? get _android =>
      bridge.bridgeApi is AndroidBridgeApi ? bridge.bridgeApi as AndroidBridgeApi : null;

  bool get _hasRouterWifiFlow =>
      defaultTargetPlatform == TargetPlatform.android || defaultTargetPlatform == TargetPlatform.linux;

  void _say(String text, {SnackBarAction? action}) {
    final context = _navigatorKey.currentContext;
    if (context == null) return;
    ScaffoldMessenger.maybeOf(context)
      ?..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(text), action: action));
  }

  Future<bool> _ensureAccess() {
    final custom = widget.ensureAccess;
    if (custom != null) return custom();
    final android = _android;
    if (android == null) return Future.value(true);
    return ensureWifiAccess(status: android.wifiPermissionStatus, request: android.requestWifiPermissions);
  }

  Future<bridge.BridgeConfig?> _runRouterSetup(BuildContext context, String? privateKey) {
    final custom = widget.routerSetup;
    if (custom != null) return custom(context, privateKey);
    final store = widget.store!;
    return Navigator.of(context).push<bridge.BridgeConfig>(MaterialPageRoute(builder: (_) => RouterSetupScreen(
      store: store,
      existingPrivateKey: privateKey,
      api: defaultTargetPlatform == TargetPlatform.linux ? LinuxRouterSetupApi() : const AndroidRouterSetupApi(),
      bridgeRunning: () => bridge.bridgeApi.status().state != bridge.BridgeState.idle,
    )));
  }

  /// Router setup behind the permission check, wherever it is started from.
  /// Returns null (after saying why) when permission is missing.
  Future<bridge.BridgeConfig?> _gatedRouterSetup(BuildContext context, String? privateKey) async {
    if (!await _ensureAccess()) {
      final android = _android;
      String? missing;
      try { missing = await android?.wifiPermissionStatus(); } catch (_) {}
      _say(missing == null || missing == 'ready'
              ? 'Setup needs the location permission to see your Wi-Fi name.'
              : missing,
          action: android == null ? null : SnackBarAction(label: 'Open app settings', onPressed: android.openAppSettings));
      return null;
    }
    if (!context.mounted) return null;
    return _runRouterSetup(context, privateKey);
  }

  /// The front door: ask for the Wi-Fi permission, run setup, apply the result.
  Future<void> _setUpRouter() async {
    final context = _navigatorKey.currentContext;
    if (context == null || widget.store == null) return;
    if (bridge.bridgeApi.status().state != bridge.BridgeState.idle) {
      _say('Disconnect the bridge before router setup.');
      return;
    }
    final config = await _gatedRouterSetup(context, _config?.privateKey);
    if (!mounted || config == null) return;
    setState(() => _config = config);
    _say('Router set up');
  }

  Future<String> _routerSummary() async {
    final config = _config;
    if (config == null) return 'Not set up';
    final host = config.endpoint.split(':').first;
    var names = '';
    try { names = await widget.store!.loadHomeWifiPatterns(); } catch (_) {}
    return names.isEmpty ? 'Set up · $host' : 'Set up · $host · home: $names';
  }

  Future<void> _openSettings() async {
    final store = widget.store;
    final navigator = _navigatorKey.currentState;
    if (store == null || navigator == null) return;
    final summary = await _routerSummary();
    if (!mounted) return;
    final android = _android;
    await navigator.push<void>(MaterialPageRoute(builder: (_) => SettingsScreen(
      routerSummary: summary,
      onRouter: _setUpRouter,
      onHomeWifi: () => navigator.push<void>(MaterialPageRoute(builder: (_) => HomeWifiScreen(
        store: store,
        requestPermissions: android?.requestWifiPermissions,
        permissionStatus: android?.wifiPermissionStatus,
        openAppSettings: android?.openAppSettings,
      ))),
      onAdvanced: _openConfig,
      onDiagnostics: android == null
          ? null
          : () => navigator.push<void>(MaterialPageRoute(builder: (_) => DiagnosticsScreen(api: android))),
    )));
  }

  Future<void> _openConfig() async {
    final store = widget.store;
    final navigator = _navigatorKey.currentState;
    if (store == null || navigator == null) return;
    await navigator.push<void>(
      MaterialPageRoute(
        builder: (_) => ConfigScreen(
          store: store,
          initialConfig: _config,
          setupRouter: _hasRouterWifiFlow ? _gatedRouterSetup : null,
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

  /// Another way in for people who already have a router QR or setup text.
  Future<void> _secondary() => _openConfig();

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
        notConfigured: widget.store == null
            ? null
            : GetStarted(
                onSetupRouter: _setUpRouter,
                secondaryLabel: 'Other ways to set up',
                onSecondary: () => _secondary(),
              ),
        onAction: _android == null
            ? null
            : (action) async {
                if (action == 'openWifiSettings') await _android!.openWifiSettings();
              },
        actions: [
          if (widget.store != null)
            IconButton(
              key: const Key('open-config'),
              tooltip: 'Settings',
              icon: const Icon(Icons.settings_outlined),
              onPressed: _openSettings,
            ),
        ],
      ),
    );
  }
}
