import 'package:cellbridge/src/keys.dart';
import 'package:cellbridge/src/router_setup_screen.dart';
import 'package:cellbridge/src/router_setup_api.dart';
import 'package:cellbridge/src/settings_store.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

const private = 'dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo=';
const public = 'hSDwCYkwp1R0i33ctD73Wg2/Og0mOBr066SpjqqbTmo=';

class MemorySettings implements SettingsBackend {
  Map<String, Object?>? value;
  @override Future<Map<String, Object?>?> read() async => value;
  @override Future<void> write(Map<String, Object?> record) async { value = record; }
}
class Keys implements KeyApi {
  @override Future<BridgeKeypair> generate() async => const BridgeKeypair(privateKey: private, publicKey: public);
  @override Future<String> derive(String privateKey) async => public;
}
class FakeSetup implements RouterSetupApi {
  String? identity;
  int starts = 0;
  int cancels = 0;
  String mode = 'waitingForInternet';
  String gatewayAddress = '192.168.8.1';
  final List<Map<String, Object?>> inputs = [];
  Map<String, Object?> offer = {};
  @override Future<String> gateway() async => gatewayAddress;
  @override Future<String?> readIdentity() async => identity;
  @override Future<void> saveIdentity(String key) async { identity = key; }
  @override Future<String?> hostPin(String endpoint) async => 'SHA256:known';
  @override Future<void> saveHostPin(String endpoint, String fingerprint) async {}
  @override Future<void> start(Map<String, Object?> input) async {
    expect(input['password'], 'temporary-password');
    expect(input['phonePublicKey'], public);
    expect(identity, private, reason: 'identity must persist before remote mutation');
    starts++;
    inputs.add(input);
    // Once the user has chosen, the router registers the phone.
    if (mode == 'choosePhone' && input['phoneChoice'] != null) mode = 'success';
  }
  @override Future<Map<String, dynamic>> snapshot() async => {
    'state': mode,
    'logs': ['Installing dependencies', if (mode == 'waitingForInternet') 'Restore router internet, then Retry'],
    if (mode == 'error') 'error': 'priority is already used; choose another priority',
    if (mode == 'choosePhone') 'phoneOptions': offer,
    if (mode == 'success') 'result': {
      'address': '10.10.10.2/24', 'peerPublicKey': public,
      'presharedKey': 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=',
      'endpoint': '192.168.8.1:51820', 'mtu': 1420, 'phonePublicKey': public,
    },
  };
  @override Future<void> cancel() async { cancels++; }
}

Future<void> open(WidgetTester tester, FakeSetup api, MemorySettings settings) async {
  await tester.pumpWidget(MaterialApp(home: RouterSetupScreen(
    api: api, keyApi: Keys(), store: SettingsStore(backend: settings), bridgeRunning: () => false,
  )));
  await tester.pumpAndSettle();
  await tester.enterText(find.byKey(const Key('router-password')), 'temporary-password');
  await tester.tap(find.text('Set up this phone'));
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 600));
}

/// What the core sends: every value here was decided by Rust. The screen must not recompute any of it.
Map<String, Object?> existing(String choice, int priority, int suggested, {int? age = 3600}) => {
  'choice': choice, 'label': '', 'priority': priority, 'handshakeAgeSeconds': age,
  'suggestedPriority': suggested, 'enabled': true,
};
Map<String, Object?> addNew(int suggested, {bool enabled = true}) => {
  'choice': 'new', 'label': '', 'priority': null, 'handshakeAgeSeconds': null,
  'suggestedPriority': suggested, 'enabled': enabled,
};
Map<String, Object?> offered(List<Map<String, Object?>> options, {String defaultChoice = 'new', bool full = false}) =>
    {'options': options, 'defaultChoice': defaultChoice, 'full': full, 'limit': 8};

Future<void> choose(WidgetTester tester, String key) async {
  final option = find.byKey(Key('phone-choice-$key'));
  await tester.ensureVisible(option);
  await tester.pump();
  await tester.tap(option);
  await tester.pump();
}

Future<void> tapContinue(WidgetTester tester) async {
  await tester.tap(find.text('Continue'));
  await tester.pump(); await tester.pump(const Duration(milliseconds: 600));
}

int shownPriority(WidgetTester tester) {
  final dropdown = tester.widget<DropdownButtonFormField<int>>(find.byType(DropdownButtonFormField<int>));
  return dropdown.initialValue!;
}

void main() {
  testWidgets('offline setup displays live output and retries with the same identity', (tester) async {
    final api = FakeSetup(); final settings = MemorySettings();
    await open(tester, api, settings);
    expect(find.text('Waiting for router internet'), findsOneWidget);
    expect(find.textContaining('Installing dependencies'), findsOneWidget);
    expect(settings.value, isNull);
    api.mode = 'success';
    await tester.tap(find.text('Retry'));
    await tester.pump(); await tester.pump(const Duration(milliseconds: 600));
    expect(api.starts, 2);
    expect(settings.value?['privateKey'], private);
    expect(settings.value?['endpoint'], '192.168.8.1:51820');
    expect(find.text('Router configured. Settings saved.'), findsOneWidget);
    final passwordField = tester.widget<TextFormField>(find.byKey(const Key('router-password')));
    expect(passwordField.controller!.text, isEmpty);
    await tester.pumpWidget(const SizedBox()); await tester.pump();
    expect(api.cancels, greaterThan(0));
  });

  testWidgets('script failure retains useful output without importing settings', (tester) async {
    final api = FakeSetup()..mode = 'error'; final settings = MemorySettings();
    await open(tester, api, settings);
    expect(find.textContaining('priority is already used'), findsOneWidget);
    expect(find.textContaining('Installing dependencies'), findsOneWidget);
    expect(settings.value, isNull);
    expect(find.text('Copy output'), findsOneWidget);
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });

  testWidgets('the screen states how much mobile data setup may use, as the core says', (tester) async {
    await tester.pumpWidget(MaterialApp(home: RouterSetupScreen(
      api: FakeSetup(), keyApi: Keys(), store: SettingsStore(backend: MemorySettings()), bridgeRunning: () => false,
      dataUseMb: () async => 3,
    )));
    await tester.pumpAndSettle();
    expect(find.textContaining('mobile data'), findsOneWidget);
    expect(find.textContaining('up to about 3 MB'), findsOneWidget);
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });

  testWidgets('the address field starts with what the API provides', (tester) async {
    final api = FakeSetup()..gatewayAddress = '10.1.2.3';
    await tester.pumpWidget(MaterialApp(home: RouterSetupScreen(
      api: api, keyApi: Keys(), store: SettingsStore(backend: MemorySettings()), bridgeRunning: () => false,
    )));
    await tester.pumpAndSettle();
    final host = tester.widget<TextFormField>(find.byKey(const Key('router-host')));
    expect(host.controller!.text, '10.1.2.3');
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });

  testWidgets('the username stays root after a failed attempt; the password is cleared', (tester) async {
    final api = FakeSetup()..mode = 'error'; final settings = MemorySettings();
    await open(tester, api, settings);
    final username = tester.widget<TextFormField>(find.byKey(const Key('router-username')));
    final password = tester.widget<TextFormField>(find.byKey(const Key('router-password')));
    expect(username.controller!.text, 'root');
    expect(password.controller!.text, isEmpty);
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });

  testWidgets('replacing a phone sends its slot and takes the priority the core suggested', (tester) async {
    final api = FakeSetup()..mode = 'choosePhone'
      ..offer = offered([addNew(3), existing('wg0', 5, 5), existing('wg1', 7, 7, age: 3 * 86400)]);
    await open(tester, api, MemorySettings());
    expect(find.text('Choose how to add this phone'), findsOneWidget);
    expect(find.byKey(const Key('phone-choice-new')), findsOneWidget);
    expect(find.text('Replace wg1'), findsOneWidget);
    expect(find.textContaining('3 days ago'), findsOneWidget);
    await choose(tester, 'wg1');
    expect(shownPriority(tester), 7);
    await tapContinue(tester);
    expect(api.inputs.last['phoneChoice'], 'wg1');
    expect(api.inputs.last['priority'], 7);
    expect(find.text('Router configured. Settings saved.'), findsOneWidget);
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });

  testWidgets('the core\'s default option and its suggested priority are what the screen starts on', (tester) async {
    final api = FakeSetup()..mode = 'choosePhone'
      ..offer = offered([addNew(3), existing('wg0', 1, 1), existing('wg1', 2, 2, age: null)]);
    await open(tester, api, MemorySettings());
    expect(find.textContaining('never connected'), findsOneWidget);
    expect(shownPriority(tester), 3);
    await tapContinue(tester);
    expect(api.inputs.last['phoneChoice'], 'new');
    expect(api.inputs.last['priority'], 3);
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });

  testWidgets('a full router: Add is disabled and the core\'s default and suggestions are used', (tester) async {
    final api = FakeSetup()..mode = 'choosePhone'
      ..offer = offered([addNew(1, enabled: false), existing('wg0', 10, 10), existing('wg1', 20, 1)],
          defaultChoice: 'wg0', full: true);
    await open(tester, api, MemorySettings());
    expect(find.text('The router has 8 phones. Replace one to add this phone.'), findsOneWidget);
    expect(shownPriority(tester), 10, reason: 'starts on the core\'s default option, wg0');
    await choose(tester, 'new');
    expect(shownPriority(tester), 10, reason: 'a disabled option cannot be selected');
    await choose(tester, 'wg1');
    expect(shownPriority(tester), 1);
    await tapContinue(tester);
    expect(api.inputs.last['phoneChoice'], 'wg1');
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });

  testWidgets('a retry sends no choice: the core remembers it and forgets it after an error', (tester) async {
    final api = FakeSetup()..mode = 'choosePhone'..offer = offered([addNew(2), existing('wg0', 1, 1)]);
    await open(tester, api, MemorySettings());
    api.mode = 'error';
    await choose(tester, 'wg0');
    await tapContinue(tester);
    expect(api.inputs.last['phoneChoice'], 'wg0');
    expect(find.text('Retry'), findsOneWidget);
    api.mode = 'choosePhone';
    // An error clears the password, so the user types it again.
    await tester.enterText(find.byKey(const Key('router-password')), 'temporary-password');
    await tester.tap(find.text('Retry'));
    await tester.pump(); await tester.pump(const Duration(milliseconds: 600));
    expect(api.inputs.last['phoneChoice'], isNull);
    expect(find.text('Choose how to add this phone'), findsOneWidget);
    await tester.pumpWidget(const SizedBox()); await tester.pump();
  });
}
