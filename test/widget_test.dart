// Smoke tests for the app shell, switching the bridge seam to fakes so no
// Rust library or Android device is needed.

import 'package:cellbridge/main.dart';
import 'package:cellbridge/src/bridge.dart';
import 'package:cellbridge/src/settings_store.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

class _IdleBridgeApi implements BridgeApi {
  @override
  Future<void> start(BridgeConfig config) async {}

  @override
  Future<void> stop() async {}

  @override
  BridgeStatus status() => const BridgeStatus(state: BridgeState.idle);

  @override
  Stats stats() => Stats(
    txBytes: BigInt.zero,
    rxBytes: BigInt.zero,
    activeFlows: BigInt.zero,
    txBytesPerSec: BigInt.zero,
    rxBytesPerSec: BigInt.zero,
  );
}

/// In-memory settings backend so the whole-app tests never touch a real
/// MethodChannel or the application-support directory.
class _MemoryBackend implements SettingsBackend {
  Map<String, Object?>? record;

  @override
  Future<Map<String, Object?>?> read() async =>
      record == null ? null : Map<String, Object?>.of(record!);

  @override
  Future<void> write(Map<String, Object?> value) async {
    record = Map<String, Object?>.of(value);
  }
}

const _savedConfig = BridgeConfig(
  privateKey: 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=',
  address: '10.7.0.2/24',
  peerPublicKey: 'BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB=',
  endpoint: '203.0.113.1:51820',
  mtu: 1420,
);

/// Installs the idle fake bridge for the duration of a test.
void _useIdleBridgeApi() {
  final original = bridgeApi;
  bridgeApi = _IdleBridgeApi();
  addTearDown(() => bridgeApi = original);
}

void main() {
  testWidgets('renders the dashboard', (tester) async {
    final original = bridgeApi;
    bridgeApi = _IdleBridgeApi();
    addTearDown(() => bridgeApi = original);

    await tester.pumpWidget(const CellBridgeApp());

    expect(find.text('CellBridge'), findsOneWidget);
    expect(find.byKey(const Key('connect-toggle')), findsOneWidget);
    expect(find.byKey(const Key('status-text')), findsOneWidget);
  });

  testWidgets('first launch with nothing saved offers router setup, not the config screen', (
    tester,
  ) async {
    _useIdleBridgeApi();
    final store = SettingsStore(backend: _MemoryBackend());

    await tester.pumpWidget(CellBridgeApp(store: store));
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('get-started-setup')), findsOneWidget);
    expect(find.byKey(const Key('connect-toggle')), findsNothing);
    expect(find.byKey(const Key('config-private-key')), findsNothing);
  });

  testWidgets('a finished setup shows the connect card and says so', (tester) async {
    _useIdleBridgeApi();
    final store = SettingsStore(backend: _MemoryBackend());
    await tester.pumpWidget(CellBridgeApp(
      store: store,
      ensureAccess: () async => true,
      routerSetup: (context, key) async => _savedConfig,
    ));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('get-started-setup')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('connect-toggle')), findsOneWidget);
    expect(find.text('Router set up'), findsOneWidget);
  });

  testWidgets('a cancelled setup leaves the get-started view', (tester) async {
    _useIdleBridgeApi();
    await tester.pumpWidget(CellBridgeApp(
      store: SettingsStore(backend: _MemoryBackend()),
      ensureAccess: () async => true,
      routerSetup: (context, key) async => null,
    ));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('get-started-setup')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('get-started-setup')), findsOneWidget);
    expect(find.text('Router set up'), findsNothing);
  });

  testWidgets('denied permission stops before router setup opens', (tester) async {
    _useIdleBridgeApi();
    var opened = 0;
    await tester.pumpWidget(CellBridgeApp(
      store: SettingsStore(backend: _MemoryBackend()),
      ensureAccess: () async => false,
      routerSetup: (context, key) async { opened++; return _savedConfig; },
    ));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('get-started-setup')));
    await tester.pumpAndSettle();
    expect(opened, 0);
    expect(find.textContaining('location'), findsOneWidget);
  });

  testWidgets('router setup started from Advanced also needs the permission', (tester) async {
    _useIdleBridgeApi();
    var opened = 0;
    final backend = _MemoryBackend()..record = encodeBridgeConfig(_savedConfig);
    await tester.pumpWidget(CellBridgeApp(
      store: SettingsStore(backend: backend),
      initialConfig: _savedConfig,
      ensureAccess: () async => false,
      routerSetup: (context, key) async { opened++; return null; },
    ));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('open-config')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('settings-advanced')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('config-setup-router')));
    await tester.pumpAndSettle();
    expect(opened, 0);
  });

  testWidgets('settings is a short list and Advanced opens the configuration', (tester) async {
    _useIdleBridgeApi();
    final backend = _MemoryBackend()..record = encodeBridgeConfig(_savedConfig);
    await tester.pumpWidget(CellBridgeApp(store: SettingsStore(backend: backend), initialConfig: _savedConfig));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('open-config')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('settings-router')), findsOneWidget);
    expect(find.byKey(const Key('settings-home-wifi')), findsOneWidget);
    expect(find.byKey(const Key('settings-diagnostics')), findsNothing, reason: 'Diagnostics is Android-only');
    await tester.tap(find.byKey(const Key('settings-advanced')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('config-private-key')), findsOneWidget);
  });

  testWidgets('a saved config does not auto-open the config screen', (
    tester,
  ) async {
    _useIdleBridgeApi();
    final backend = _MemoryBackend()..record = encodeBridgeConfig(_savedConfig);
    final store = SettingsStore(backend: backend);

    await tester.pumpWidget(
      CellBridgeApp(store: store, initialConfig: _savedConfig),
    );
    await tester.pumpAndSettle();

    expect(find.byKey(const Key('config-private-key')), findsNothing);
    expect(find.byKey(const Key('connect-toggle')), findsOneWidget);
  });
}
