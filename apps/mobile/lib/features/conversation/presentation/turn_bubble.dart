import 'package:flutter/material.dart';

import '../data/models.dart';

/// One chat message. User bubbles sit on the right and carry WPM and grammar feedback.
class TurnBubble extends StatelessWidget {
  const TurnBubble({super.key, required this.turn});

  final ConversationTurn turn;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final user = turn.isUser;
    final body = switch (turn) {
      ConversationTurn(text: '', audio: true, status: TurnStatus.queued || TurnStatus.processing) => Text(
        'Mentranskripsi rekaman…',
        style: text.bodyLarge?.copyWith(fontStyle: FontStyle.italic),
      ),
      ConversationTurn(text: '', audio: true) => Text(
        '(rekaman)',
        style: text.bodyLarge?.copyWith(fontStyle: FontStyle.italic),
      ),
      _ => SelectableText(turn.text, style: text.bodyLarge),
    };
    return Align(
      alignment: user ? Alignment.centerRight : Alignment.centerLeft,
      child: FractionallySizedBox(
        widthFactor: 0.88,
        alignment: user ? Alignment.centerRight : Alignment.centerLeft,
        child: Align(
          alignment: user ? Alignment.centerRight : Alignment.centerLeft,
          child: Card(
            key: Key('turn-${turn.seq}'),
            color: user ? scheme.primaryContainer : scheme.surfaceContainerHigh,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 6,
                children: [
                  body,
                  if (user && (turn.audio || turn.wpm != null))
                    Wrap(
                      spacing: 6,
                      runSpacing: 4,
                      children: [
                        if (turn.audio) const _Tag(icon: Icons.mic, label: 'Rekaman'),
                        if (turn.wpm != null) _Tag(icon: Icons.speed, label: '${turn.wpm!.round()} kata/menit'),
                      ],
                    ),
                  if (turn.status == TurnStatus.failed)
                    Text(turn.errorMessage, style: text.bodyMedium?.copyWith(color: scheme.error)),
                  if (user && turn.status == TurnStatus.done) GrammarFeedback(turn: turn),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// The assistant reply while it streams in.
class StreamingBubble extends StatelessWidget {
  const StreamingBubble({super.key, required this.text});

  final String text;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Align(
      alignment: Alignment.centerLeft,
      child: FractionallySizedBox(
        widthFactor: 0.88,
        alignment: Alignment.centerLeft,
        child: Align(
          alignment: Alignment.centerLeft,
          child: Card(
            key: const Key('streaming-reply'),
            color: scheme.surfaceContainerHigh,
            child: Padding(
              padding: const EdgeInsets.all(12),
              child: text.isEmpty
                  ? const Row(
                      mainAxisSize: MainAxisSize.min,
                      spacing: 8,
                      children: [
                        SizedBox.square(dimension: 16, child: CircularProgressIndicator(strokeWidth: 2)),
                        Flexible(child: Text('Menyiapkan balasan…')),
                      ],
                    )
                  : Text(text, style: Theme.of(context).textTheme.bodyLarge),
            ),
          ),
        ),
      ),
    );
  }
}

/// Grammar issues of one user turn ("Tata bahasa sudah baik" when there are none).
class GrammarFeedback extends StatelessWidget {
  const GrammarFeedback({super.key, required this.turn});

  final ConversationTurn turn;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final scheme = Theme.of(context).colorScheme;
    if (turn.grammarIssues.isEmpty) {
      return Row(
        spacing: 6,
        children: [
          Icon(Icons.check_circle, size: 16, color: scheme.primary),
          Flexible(child: Text('Tata bahasa sudah baik', style: text.bodySmall)),
        ],
      );
    }
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: 4,
      children: [
        Text('Perbaikan (${turn.grammarIssues.length})', style: text.labelLarge),
        for (final issue in turn.grammarIssues)
          Text.rich(
            TextSpan(
              children: [
                if (issue.excerpt.isNotEmpty) ...[
                  TextSpan(
                    text: issue.excerpt,
                    style: TextStyle(decoration: TextDecoration.lineThrough, color: scheme.error),
                  ),
                  const TextSpan(text: ' → '),
                  TextSpan(
                    text: issue.suggestion,
                    style: const TextStyle(fontWeight: FontWeight.w600),
                  ),
                  const TextSpan(text: ' · '),
                ],
                TextSpan(text: issue.message),
              ],
            ),
            style: text.bodySmall,
          ),
      ],
    );
  }
}

class _Tag extends StatelessWidget {
  const _Tag({required this.icon, required this.label});
  final IconData icon;
  final String label;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    spacing: 4,
    children: [
      Icon(icon, size: 14),
      Flexible(child: Text(label, style: Theme.of(context).textTheme.labelMedium)),
    ],
  );
}

/// Small "Mode uji" chip for results of the placeholder AI providers.
class TestModeChip extends StatelessWidget {
  const TestModeChip({super.key});

  @override
  Widget build(BuildContext context) => const Tooltip(
    message: 'Balasan dibuat oleh penyedia AI uji, bukan model sungguhan.',
    child: Chip(label: Text('Mode uji'), visualDensity: VisualDensity.compact),
  );
}

/// Compact form of [TestModeChip] for narrow app bars.
class TestModeIcon extends StatelessWidget {
  const TestModeIcon({super.key});

  @override
  Widget build(BuildContext context) => const Tooltip(
    message: 'Mode uji: balasan dibuat oleh penyedia AI uji, bukan model sungguhan.',
    child: Padding(padding: EdgeInsets.symmetric(horizontal: 8), child: Icon(Icons.science_outlined)),
  );
}
