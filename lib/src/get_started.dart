import 'package:flutter/material.dart';

/// What the home screen shows before anything is saved.
class GetStarted extends StatelessWidget {
  const GetStarted({
    super.key,
    required this.onSetupRouter,
    this.onSecondary,
    this.secondaryLabel,
  });

  final Future<void> Function() onSetupRouter;

  /// Another way in: scan a QR on Android, paste setup on Linux.
  final VoidCallback? onSecondary;
  final String? secondaryLabel;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 32),
    child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
      const Icon(Icons.router_outlined, size: 64),
      const SizedBox(height: 16),
      Text('Set up your router', textAlign: TextAlign.center, style: Theme.of(context).textTheme.headlineSmall),
      const SizedBox(height: 8),
      const Text(
        'Join the router’s Wi-Fi, then let this phone set it up. It takes about a minute.',
        textAlign: TextAlign.center,
      ),
      const SizedBox(height: 24),
      FilledButton.icon(
        key: const Key('get-started-setup'),
        onPressed: onSetupRouter,
        icon: const Icon(Icons.router_outlined),
        label: const Text('Set up router'),
      ),
      if (onSecondary != null && secondaryLabel != null) ...[
        const SizedBox(height: 8),
        OutlinedButton(
          key: const Key('get-started-secondary'),
          onPressed: onSecondary,
          child: Text(secondaryLabel!),
        ),
      ],
    ]),
  );
}

/// Whether home Wi-Fi names can be read, asking for the permission once if not.
/// The platform's request returns as soon as its dialog is up, so after asking
/// this keeps checking until the user has answered or [waitUpTo] passes.
/// A failing platform call counts as "not allowed".
Future<bool> ensureWifiAccess({
  required Future<String> Function() status,
  required Future<void> Function() request,
  Duration pollEvery = const Duration(milliseconds: 500),
  Duration waitUpTo = const Duration(seconds: 25),
}) async {
  try {
    if (await status() == 'ready') return true;
    await request();
    final deadline = DateTime.now().add(waitUpTo);
    while (true) {
      if (await status() == 'ready') return true;
      if (DateTime.now().isAfter(deadline)) return false;
      await Future<void>.delayed(pollEvery);
    }
  } catch (_) {
    return false;
  }
}
