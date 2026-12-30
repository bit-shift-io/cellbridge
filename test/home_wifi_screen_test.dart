import 'package:cellbridge/src/bridge.dart';
import 'package:cellbridge/src/home_wifi_screen.dart';
import 'package:cellbridge/src/settings_store.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

class _Memory implements SettingsBackend {
  Map<String, Object?>? value;
  @override
  Future<Map<String, Object?>?> read() async => value == null ? null : {...value!};
  @override
  Future<void> write(Map<String, Object?> v) async => value = {...v};
}

const _key = 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=';
const _config = BridgeConfig(
  privateKey: _key, address: '10.7.0.2/24', peerPublicKey: _key, endpoint: '192.0.2.1:51820', mtu: 1420);

Future<void> _open(WidgetTester tester, SettingsStore store,
    {Future<void> Function()? request, Future<String> Function()? status, Future<void> Function()? appSettings}) async {
  await tester.pumpWidget(MaterialApp(home: HomeWifiScreen(
    store: store, requestPermissions: request, permissionStatus: status, openAppSettings: appSettings)));
  await tester.pumpAndSettle();
}

void main() {
  testWidgets('shows the saved names', (tester) async {
    final store = SettingsStore(backend: _Memory());
    await store.saveHomeWifiPatterns('spud*, cabin');
    await _open(tester, store);
    expect(find.text('spud*, cabin'), findsOneWidget);
  });

  testWidgets('save writes only the patterns and leaves the configuration alone', (tester) async {
    final store = SettingsStore(backend: _Memory());
    await store.save(_config);
    await _open(tester, store);
    await tester.enterText(find.byKey(const Key('home-wifi-names')), 'cabin');
    await tester.tap(find.byKey(const Key('home-wifi-save')));
    await tester.pumpAndSettle();
    expect(await store.loadHomeWifiPatterns(), 'cabin');
    expect((await store.load())!.privateKey, _key);
  });

  testWidgets('an empty field can be saved', (tester) async {
    final store = SettingsStore(backend: _Memory());
    await _open(tester, store);
    await tester.enterText(find.byKey(const Key('home-wifi-names')), '');
    await tester.tap(find.byKey(const Key('home-wifi-save')));
    await tester.pumpAndSettle();
    expect(await store.loadHomeWifiPatterns(), '');
  });

  testWidgets('the permission button asks for the permission', (tester) async {
    var requests = 0;
    await _open(tester, SettingsStore(backend: _Memory()),
        request: () async { requests++; }, status: () async => 'ready');
    expect(find.textContaining('Android requires location'), findsOneWidget);
    await tester.tap(find.byKey(const Key('home-wifi-permission')));
    expect(requests, 1);
  });

  testWidgets('a missing permission is explained and offers app settings', (tester) async {
    var opened = 0;
    await _open(tester, SettingsStore(backend: _Memory()),
        request: () async {}, status: () async => 'Grant precise location permission',
        appSettings: () async { opened++; });
    expect(find.text('Grant precise location permission'), findsOneWidget);
    await tester.tap(find.byKey(const Key('home-wifi-app-settings')));
    expect(opened, 1);
  });

  testWidgets('without permission callbacks (Linux) the permission block is absent', (tester) async {
    await _open(tester, SettingsStore(backend: _Memory()));
    expect(find.byKey(const Key('home-wifi-permission')), findsNothing);
    expect(find.textContaining('Android requires'), findsNothing);
  });
}
