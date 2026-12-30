import 'dart:convert';
import 'dart:io';

import 'package:cellbridge/src/router_setup_api.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late Directory dir;
  late List<Map<String, Object?>> started;

  LinuxRouterSetupApi api({String routes = ''}) => LinuxRouterSetupApi(
    configDir: dir.path,
    run: (exe, args) async => ProcessResult(0, 0, exe == 'ip' ? routes : '', ''),
    rustStart: ({required host, required port, required requestJson}) async =>
        started.add({'host': host, 'port': port, 'request': jsonDecode(requestJson)}),
    rustSnapshot: () async => '{"state":"idle","logs":[]}',
    rustCancel: () async {},
    // Stands in for the core's rule so the test shows what the API hands it.
    defaultAddress: ({String? gateway}) async => gateway ?? 'core-default',
  );

  setUp(() {
    dir = Directory.systemTemp.createTempSync('cellbridge-setup');
    started = [];
  });
  tearDown(() => dir.deleteSync(recursive: true));

  test('the gateway is the Wi-Fi default route\'s', () async {
    final a = api(routes: 'default dev clat scope link metric 12000\n'
        'default via 192.168.8.1 dev wlan0 proto dhcp metric 600\n');
    expect(await a.gateway(), '192.168.8.1');
  });

  test('with no Wi-Fi default route the core is asked for the default address', () async {
    final a = api(routes: 'default dev clat scope link metric 12000\n');
    expect(await a.gateway(), 'core-default');
  });

  test('keeps the identity and host pins', () async {
    final a = api();
    expect(await a.readIdentity(), isNull);
    await a.saveIdentity('key');
    await a.saveHostPin('192.168.8.1:22', 'SHA256:abc');
    expect(await a.readIdentity(), 'key');
    expect(await a.hostPin('192.168.8.1:22'), 'SHA256:abc');
    expect(await a.hostPin('192.168.8.1:2222'), isNull);
  });

  test('sends the address apart from the request', () async {
    await api().start({
      'host': '192.168.8.1', 'port': 22, 'username': 'root', 'password': 'pw',
      'priority': 1, 'phonePublicKey': 'pub', 'expectedFingerprint': null, 'phoneChoice': 'wg1',
    });
    expect(started.single['host'], '192.168.8.1');
    expect(started.single['port'], 22);
    expect((started.single['request'] as Map).keys,
        unorderedEquals(['username', 'password', 'priority', 'phonePublicKey', 'expectedFingerprint', 'phoneChoice']));
  });
}
