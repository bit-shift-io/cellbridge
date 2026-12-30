import 'package:cellbridge/src/settings_screen.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

Widget _app({
  String summary = 'Not set up',
  void Function(String)? tapped,
  bool diagnostics = true,
}) => MaterialApp(home: SettingsScreen(
  routerSummary: summary,
  onRouter: () async => tapped?.call('router'),
  onHomeWifi: () => tapped?.call('wifi'),
  onAdvanced: () => tapped?.call('advanced'),
  onDiagnostics: diagnostics ? () => tapped?.call('diagnostics') : null,
));

void main() {
  testWidgets('lists Router, Home Wi-Fi and Advanced with the router summary', (tester) async {
    await tester.pumpWidget(_app(summary: 'spud_2 · 192.0.2.1'));
    expect(find.byKey(const Key('settings-router')), findsOneWidget);
    expect(find.byKey(const Key('settings-home-wifi')), findsOneWidget);
    expect(find.byKey(const Key('settings-advanced')), findsOneWidget);
    expect(find.text('spud_2 · 192.0.2.1'), findsOneWidget);
  });

  testWidgets('each row runs its own callback', (tester) async {
    final taps = <String>[];
    await tester.pumpWidget(_app(tapped: taps.add));
    for (final key in ['settings-router', 'settings-home-wifi', 'settings-advanced', 'settings-diagnostics']) {
      await tester.tap(find.byKey(Key(key)));
      await tester.pump();
    }
    expect(taps, ['router', 'wifi', 'advanced', 'diagnostics']);
  });

  testWidgets('without a diagnostics callback the row is absent', (tester) async {
    await tester.pumpWidget(_app(diagnostics: false));
    expect(find.byKey(const Key('settings-diagnostics')), findsNothing);
  });
}
