import 'dart:convert';
import 'dart:io';

import 'package:cellbridge/src/bridge.dart';
import 'package:cellbridge/src/linux_bridge.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  late String? statusText;
  late DateTime now;
  late List<List<String>> commands;
  late Directory dir;

  LinuxBridgeApi api({int exitCode = 0}) => LinuxBridgeApi(
    user: 'phone',
    configDir: dir.path,
    read: (_) async => statusText,
    run: (exe, args) async {
      commands.add([exe, ...args]);
      return ProcessResult(0, exitCode, '', exitCode == 0 ? '' : 'denied');
    },
    now: () => now,
  );

  String status(String state, {int rx = 0, int tx = 0, String error = ''}) =>
      jsonEncode({
        'state': state,
        'error': error,
        'rxBytes': rx,
        'txBytes': tx,
        'egress': 'clat',
        'time': now.millisecondsSinceEpoch ~/ 1000,
      });

  setUp(() {
    statusText = null;
    now = DateTime.fromMillisecondsSinceEpoch(1800000000000);
    commands = [];
    dir = Directory.systemTemp.createTempSync('cellbridge-test');
  });
  tearDown(() => dir.deleteSync(recursive: true));

  test('no status file is idle', () async {
    final a = api();
    await a.refresh();
    expect(a.status().state, BridgeState.idle);
  });

  test('reads the state, reason and path', () async {
    final a = api();
    statusText = status('connected');
    await a.refresh();
    expect(a.status().state, BridgeState.connected);
    expect(a.status().error, isNull);
    expect(a.egress, 'clat');

    statusText = status('error', error: 'no mobile data');
    await a.refresh();
    expect(a.status(), const BridgeStatus(state: BridgeState.error, error: 'no mobile data'));
  });

  test('a stale status is idle', () async {
    final a = api();
    statusText = status('connected');
    now = now.add(const Duration(seconds: 30));
    await a.refresh();
    expect(a.status().state, BridgeState.idle);
  });

  test('counts the router\'s bytes as the uplink and rates from deltas', () async {
    final a = api();
    statusText = status('connected', rx: 1000, tx: 5000);
    await a.refresh();
    expect(a.stats().txBytes, BigInt.from(1000));
    expect(a.stats().rxBytes, BigInt.from(5000));
    expect(a.stats().txBytesPerSec, BigInt.zero);

    now = now.add(const Duration(seconds: 2));
    statusText = status('connected', rx: 3000, tx: 25000);
    await a.refresh();
    expect(a.stats().txBytesPerSec, BigInt.from(1000));
    expect(a.stats().rxBytesPerSec, BigInt.from(10000));
  });

  test('start writes an owner-only config and starts the user\'s unit', () async {
    final a = api();
    await a.start(const BridgeConfig(
      privateKey: 'cHJpdmF0ZQ==',
      address: '10.10.10.2/24',
      peerPublicKey: 'cGVlcg==',
      endpoint: '192.168.8.1:51820',
      mtu: 1420,
    ));
    final config = jsonDecode(File('${dir.path}/phone.conf').readAsStringSync())
        as Map<String, dynamic>;
    expect(config['address'], '10.10.10.2/24');
    expect(config['privateKey'], 'cHJpdmF0ZQ==');
    expect(config['presharedKey'], '');
    expect(File('${dir.path}/enabled').existsSync(), isTrue);
    expect(commands.first, ['chmod', '600', '${dir.path}/phone.conf']);
    expect(commands.last, ['systemctl', 'restart', 'cellbridge-linux@phone.service']);
  });

  test('stop clears the autostart mark and stops the unit', () async {
    File('${dir.path}/enabled').writeAsStringSync('');
    final a = api();
    await a.stop();
    expect(File('${dir.path}/enabled').existsSync(), isFalse);
    expect(commands.last, ['systemctl', 'stop', 'cellbridge-linux@phone.service']);
  });

  test('a refused systemctl is an error', () async {
    final a = api(exitCode: 1);
    expect(a.stop(), throwsStateError);
  });
}
