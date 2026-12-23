import 'package:flutter/material.dart';

/// Asks for the router's setup text, the `CELLBRIDGE1:{...}` line that
/// `cellbridge-setup.sh` prints with its QR, where there is no camera
/// scanner (Linux). Returns null if cancelled.
Future<String?> pasteSetupPayload(BuildContext context) {
  final controller = TextEditingController();
  return showDialog<String>(
    context: context,
    builder: (context) => AlertDialog(
      title: const Text('Paste router setup'),
      content: TextField(
        key: const Key('paste-setup-field'),
        controller: controller,
        autofocus: true,
        maxLines: 4,
        decoration: const InputDecoration(
          hintText: 'CELLBRIDGE1:{...}',
          helperText: 'The line cellbridge-setup.sh prints with its QR',
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('paste-setup-use'),
          onPressed: () => Navigator.of(context).pop(controller.text.trim()),
          child: const Text('Use'),
        ),
      ],
    ),
  ).whenComplete(controller.dispose);
}
