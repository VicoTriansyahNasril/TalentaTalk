import 'package:flutter/material.dart';

import '../data/models.dart';

/// Wrapping chips for the phonemes a talent got wrong most often ("θ · 2/3 salah").
class WeakPhonemes extends StatelessWidget {
  const WeakPhonemes({super.key, required this.phonemes});

  final List<WeakPhoneme> phonemes;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    if (phonemes.isEmpty) {
      return const Text('Tidak ada fonem yang bermasalah. Hebat!', key: Key('no-weak-phonemes'));
    }
    return Wrap(
      spacing: 8,
      runSpacing: 8,
      children: [
        for (final w in phonemes)
          Semantics(
            label: 'Fonem ${w.phoneme}: ${w.errors} dari ${w.occurrences} salah',
            excludeSemantics: true,
            child: Container(
              key: Key('weak-${w.phoneme}'),
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
              decoration: BoxDecoration(color: scheme.errorContainer, borderRadius: BorderRadius.circular(16)),
              child: Text(
                '${w.phoneme} · ${w.errors}/${w.occurrences} salah',
                style: TextStyle(color: scheme.onErrorContainer),
              ),
            ),
          ),
      ],
    );
  }
}

/// Short verdict for a 0–100 score.
String verdictFor(double score) => score >= 80
    ? 'Bagus sekali!'
    : score >= 50
    ? 'Cukup baik, terus berlatih.'
    : 'Perlu latihan lagi.';
