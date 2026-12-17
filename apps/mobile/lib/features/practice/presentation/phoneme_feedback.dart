import 'package:flutter/material.dart';

import '../data/models.dart';

/// Per-phoneme chips (wrapping, so they fit any width and text size) plus a legend.
class PhonemeFeedback extends StatelessWidget {
  const PhonemeFeedback({super.key, required this.phonemes});

  final List<PhonemeScore> phonemes;

  static (Color background, Color foreground, String label) style(ColorScheme scheme, PhonemeStatus status) =>
      switch (status) {
        PhonemeStatus.correct => (Colors.green.shade100, Colors.green.shade900, 'Benar'),
        PhonemeStatus.substituted => (Colors.orange.shade100, Colors.orange.shade900, 'Salah ucap'),
        PhonemeStatus.missing => (scheme.errorContainer, scheme.onErrorContainer, 'Terlewat'),
        PhonemeStatus.extra => (scheme.surfaceContainerHighest, scheme.onSurfaceVariant, 'Tambahan'),
      };

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: 12,
      children: [
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            for (final (i, p) in phonemes.indexed)
              Builder(
                builder: (context) {
                  final (bg, fg, label) = style(scheme, p.status);
                  final main = p.status == PhonemeStatus.extra ? '+${p.spoken}' : p.expected;
                  final detail = p.status == PhonemeStatus.substituted ? '→ ${p.spoken}' : null;
                  return Semantics(
                    label: '${p.expected.isEmpty ? p.spoken : p.expected}: $label',
                    excludeSemantics: true,
                    child: Container(
                      key: Key('phoneme-$i'),
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
                      decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(12)),
                      child: Column(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Text(main, style: text.titleMedium?.copyWith(color: fg)),
                          if (detail != null) Text(detail, style: text.bodySmall?.copyWith(color: fg)),
                        ],
                      ),
                    ),
                  );
                },
              ),
          ],
        ),
        Wrap(
          spacing: 16,
          runSpacing: 4,
          children: [
            for (final status in PhonemeStatus.values)
              Row(
                mainAxisSize: MainAxisSize.min,
                spacing: 6,
                children: [
                  Container(
                    width: 12,
                    height: 12,
                    decoration: BoxDecoration(color: style(scheme, status).$1, shape: BoxShape.circle),
                  ),
                  Flexible(child: Text(style(scheme, status).$3, style: text.bodySmall)),
                ],
              ),
          ],
        ),
      ],
    );
  }
}
