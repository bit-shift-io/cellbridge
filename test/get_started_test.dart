import 'package:cellbridge/src/get_started.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('offers router setup and an optional second way in', (tester) async {
    var setups = 0, seconds = 0;
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: GetStarted(
      onSetupRouter: () async { setups++; },
      secondaryLabel: 'Scan QR', onSecondary: () { seconds++; },
    ))));
    await tester.tap(find.byKey(const Key('get-started-setup')));
    await tester.tap(find.byKey(const Key('get-started-secondary')));
    expect((setups, seconds), (1, 1));
    expect(find.text('Scan QR'), findsOneWidget);
  });

  testWidgets('without a second way only setup is shown', (tester) async {
    await tester.pumpWidget(MaterialApp(home: Scaffold(body: GetStarted(onSetupRouter: () async {}))));
    expect(find.byKey(const Key('get-started-secondary')), findsNothing);
  });

  group('ensureWifiAccess', () {
    test('already ready: no request', () async {
      var requests = 0;
      expect(await ensureWifiAccess(status: () async => 'ready', request: () async { requests++; }), isTrue);
      expect(requests, 0);
    });

    test('missing, then granted after the request', () async {
      final answers = ['Grant precise location', 'ready'];
      var requests = 0;
      expect(await ensureWifiAccess(status: () async => answers.removeAt(0), request: () async { requests++; }), isTrue);
      expect(requests, 1);
    });

    test('granted a moment after the dialog closes: waits for it', () async {
      final answers = ['Grant precise location', 'Grant precise location', 'Grant precise location', 'ready'];
      expect(await ensureWifiAccess(
        status: () async => answers.length > 1 ? answers.removeAt(0) : answers.first,
        request: () async {},
        pollEvery: const Duration(milliseconds: 1),
        waitUpTo: const Duration(seconds: 2),
      ), isTrue);
    });

    test('still missing after the request: not allowed', () async {
      expect(await ensureWifiAccess(status: () async => 'Grant precise location', request: () async {},
          pollEvery: const Duration(milliseconds: 1), waitUpTo: const Duration(milliseconds: 20)), isFalse);
    });

    test('a failing platform call is treated as not allowed', () async {
      expect(await ensureWifiAccess(status: () async => throw StateError('x'), request: () async {}), isFalse);
    });
  });
}
