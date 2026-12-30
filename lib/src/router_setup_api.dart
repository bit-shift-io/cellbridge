import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';

import 'rust/api.dart' as rust;

/// Thin skin over Android socket/storage services and the Rust setup job.
/// SSH credentials only cross [start]; there is no credential-storage API.
abstract class RouterSetupApi {
  Future<String> gateway();
  Future<String?> readIdentity();
  Future<void> saveIdentity(String key);
  Future<String?> hostPin(String endpoint);
  Future<void> saveHostPin(String endpoint, String fingerprint);
  Future<void> start(Map<String, Object?> input);
  Future<Map<String, dynamic>> snapshot();
  Future<void> cancel();
}

class AndroidRouterSetupApi implements RouterSetupApi {
  const AndroidRouterSetupApi({
    this.channel = const MethodChannel('dev.cellbridge/router-setup'),
    this.defaultAddress = rust.routerDefaultAddress,
  });
  final MethodChannel channel;
  final Future<String> Function({String? gateway}) defaultAddress;
  /// The platform reports the Wi-Fi gateway; the core decides what to prefill.
  @override Future<String> gateway() async =>
      defaultAddress(gateway: await channel.invokeMethod<String>('gateway'));
  @override Future<String?> readIdentity() => channel.invokeMethod<String>('identity');
  @override Future<void> saveIdentity(String key) => channel.invokeMethod<void>('saveIdentity', {'privateKey': key});
  @override Future<String?> hostPin(String endpoint) => channel.invokeMethod<String>('hostPin', {'endpoint': endpoint});
  @override Future<void> saveHostPin(String endpoint, String fingerprint) => channel.invokeMethod<void>('saveHostPin', {'endpoint': endpoint, 'fingerprint': fingerprint});
  @override Future<void> start(Map<String, Object?> input) => channel.invokeMethod<void>('start', input);
  @override Future<Map<String, dynamic>> snapshot() async {
    final text = await channel.invokeMethod<String>('snapshot');
    return jsonDecode(text ?? '{"state":"idle","logs":[]}') as Map<String, dynamic>;
  }
  @override Future<void> cancel() => channel.invokeMethod<void>('cancel');
}

/// Router setup on a Linux phone: the Rust core opens the SSH connection
/// itself. The phone's key and the router's host-key pins live in an
/// owner-only file beside the bridge's configuration.
class LinuxRouterSetupApi implements RouterSetupApi {
  LinuxRouterSetupApi({
    String? configDir,
    this.run = Process.run,
    this.rustStart = rust.startRouterSetup,
    this.rustSnapshot = rust.routerSetupSnapshot,
    this.rustCancel = rust.cancelRouterSetup,
    this.defaultAddress = rust.routerDefaultAddress,
  }) : configDir =
           configDir ??
           '${Platform.environment['XDG_CONFIG_HOME'] ?? '${Platform.environment['HOME']}/.config'}/cellbridge';

  final String configDir;
  final Future<ProcessResult> Function(String, List<String>) run;
  final Future<void> Function({required String host, required int port, required String requestJson}) rustStart;
  final Future<String> Function() rustSnapshot;
  final Future<void> Function() rustCancel;
  final Future<String> Function({String? gateway}) defaultAddress;

  File get _file => File('$configDir/router-setup.json');

  Future<Map<String, dynamic>> _load() async {
    try {
      return jsonDecode(await _file.readAsString()) as Map<String, dynamic>;
    } on FileSystemException {
      return {};
    } on FormatException {
      return {};
    }
  }

  Future<void> _save(Map<String, dynamic> value) async {
    await _file.parent.create(recursive: true);
    if (!await _file.exists()) await _file.writeAsString('');
    await run('chmod', ['600', _file.path]);
    await _file.writeAsString(jsonEncode(value), flush: true);
  }

  /// The first IPv4 default route through a gateway: the Wi-Fi router's,
  /// as mobile data's routes have none.
  @override
  Future<String> gateway() async {
    final result = await run('ip', ['-4', 'route', 'show', 'default']);
    final match = RegExp(r'default via (\d+\.\d+\.\d+\.\d+)').firstMatch('${result.stdout}');
    return defaultAddress(gateway: match?.group(1));
  }

  @override
  Future<String?> readIdentity() async => (await _load())['phonePrivateKey'] as String?;
  @override
  Future<void> saveIdentity(String key) async => _save({...await _load(), 'phonePrivateKey': key});
  @override
  Future<String?> hostPin(String endpoint) async =>
      ((await _load())['hostPins'] as Map<String, dynamic>?)?[endpoint] as String?;
  @override
  Future<void> saveHostPin(String endpoint, String fingerprint) async {
    final value = await _load();
    final pins = {...?(value['hostPins'] as Map<String, dynamic>?), endpoint: fingerprint};
    await _save({...value, 'hostPins': pins});
  }

  @override
  Future<void> start(Map<String, Object?> input) => rustStart(
    host: input['host'] as String,
    port: input['port'] as int,
    requestJson: jsonEncode({
      for (final key in ['username', 'password', 'priority', 'phonePublicKey', 'expectedFingerprint', 'phoneChoice'])
        key: input[key],
    }),
  );

  @override
  Future<Map<String, dynamic>> snapshot() async =>
      jsonDecode(await rustSnapshot()) as Map<String, dynamic>;
  @override
  Future<void> cancel() => rustCancel();
}
