import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/realtime/realtime_client.dart';
import '../data/audio_recorder.dart';
import '../data/models.dart';
import '../data/practice_repository.dart';
import 'attempt_cubit.dart';
import 'layout.dart';
import 'phoneme_feedback.dart';

typedef RecorderFactory = AudioRecorderPort Function();

/// Record one item and show its score with per-phoneme feedback.
class PracticeItemPage extends StatelessWidget {
  const PracticeItemPage({super.key, required this.item});

  final PracticeItem item;

  @override
  Widget build(BuildContext context) {
    return BlocProvider(
      create: (context) {
        final realtime = RealtimeClient.maybeOf(context);
        // With realtime the score usually arrives as an event; polling is only the fallback.
        return AttemptCubit(
          repository: context.read<PracticeRepository>(),
          recorder: context.read<RecorderFactory>()(),
          itemId: item.id,
          events: realtime?.events,
          pollInterval: Duration(seconds: realtime == null ? 1 : 3),
          maxPolls: realtime == null ? 60 : 20,
        );
      },
      child: PracticeItemView(item: item),
    );
  }
}

class PracticeItemView extends StatelessWidget {
  const PracticeItemView({super.key, required this.item});

  final PracticeItem item;

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: Text('Latihan ${item.kind.label}')),
      // Left/right insets (landscape notch); the record bar handles the bottom inset.
      body: SafeArea(
        top: false,
        bottom: false,
        child: LayoutBuilder(
          builder: (context, box) {
            final wide = box.maxWidth >= kTwoPaneBreakpoint;
            final info = _ItemCard(item: item);
            const result = _ResultPanel();
            return SingleChildScrollView(
              padding: const EdgeInsets.all(16),
              child: MaxWidth(
                maxWidth: kMaxContentWidth,
                child: wide
                    ? Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        spacing: 24,
                        children: [
                          Expanded(child: info),
                          const Expanded(child: result),
                        ],
                      )
                    : Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: 16, children: [info, result]),
              ),
            );
          },
        ),
      ),
      bottomNavigationBar: const _RecordBar(),
    );
  }
}

class _ItemCard extends StatelessWidget {
  const _ItemCard({required this.item});
  final PracticeItem item;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 8,
          children: [
            Text(item.text, key: const Key('item-text'), style: text.headlineMedium),
            Text(item.ipa, style: text.titleMedium?.copyWith(color: Theme.of(context).colorScheme.primary)),
            if (item.meaning != null) Text(item.meaning!, style: text.bodyLarge),
            Text('Kategori: ${item.category}', style: text.bodySmall),
          ],
        ),
      ),
    );
  }
}

class _ResultPanel extends StatelessWidget {
  const _ResultPanel();

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final cubit = context.read<AttemptCubit>();
    return BlocBuilder<AttemptCubit, AttemptState>(
      builder: (context, state) => switch (state) {
        AttemptIdle() => Text(
          'Tekan "Rekam", lalu ucapkan teks di atas dengan jelas. Maksimal ${cubit.maxDuration.inSeconds} detik.',
          style: text.bodyLarge,
        ),
        AttemptRecording(:final elapsed) => Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: 8,
          children: [
            Text('Merekam… ucapkan sekarang', style: text.titleMedium),
            LinearProgressIndicator(value: elapsed.inMilliseconds / cubit.maxDuration.inMilliseconds),
          ],
        ),
        AttemptUploading() => const _Busy('Mengunggah rekaman…'),
        AttemptScoring() => const _Busy('Menilai pengucapan…'),
        AttemptScored(:final attempt) => _ScoreCard(attempt: attempt),
        AttemptFailed(:final message) => Card(
          color: Theme.of(context).colorScheme.errorContainer,
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Text(
              message,
              key: const Key('attempt-error'),
              style: TextStyle(color: Theme.of(context).colorScheme.onErrorContainer),
            ),
          ),
        ),
      },
    );
  }
}

class _Busy extends StatelessWidget {
  const _Busy(this.label);
  final String label;

  @override
  Widget build(BuildContext context) => Row(
    spacing: 12,
    children: [
      const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2)),
      Expanded(child: Text(label)),
    ],
  );
}

class _ScoreCard extends StatelessWidget {
  const _ScoreCard({required this.attempt});
  final Attempt attempt;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final score = attempt.score ?? 0;
    final verdict = score >= 80
        ? 'Bagus sekali!'
        : score >= 50
        ? 'Cukup baik, terus berlatih.'
        : 'Perlu latihan lagi.';
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 12,
          children: [
            Wrap(
              crossAxisAlignment: WrapCrossAlignment.end,
              spacing: 8,
              children: [
                Text(score.toStringAsFixed(0), key: const Key('attempt-score'), style: text.displayMedium),
                Padding(
                  padding: const EdgeInsets.only(bottom: 8),
                  child: Text('/ 100', style: text.titleMedium),
                ),
              ],
            ),
            Text(verdict, style: text.titleMedium),
            PhonemeFeedback(phonemes: attempt.phonemes),
            if ((attempt.spokenIpa ?? '').isNotEmpty) Text('Terdengar: /${attempt.spokenIpa}/', style: text.bodyMedium),
            if (attempt.isPlaceholderScore)
              Text(
                'Mode uji: skor berasal dari penilai sementara, bukan model pengenalan suara.',
                style: text.bodySmall?.copyWith(fontStyle: FontStyle.italic),
              ),
          ],
        ),
      ),
    );
  }
}

/// Record/stop button pinned to the bottom, above the home indicator and gesture bar.
class _RecordBar extends StatelessWidget {
  const _RecordBar();

  String _clock(Duration d) => '${d.inMinutes}:${(d.inSeconds % 60).toString().padLeft(2, '0')}';

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<AttemptCubit>();
    final scheme = Theme.of(context).colorScheme;
    return Material(
      elevation: 3,
      color: scheme.surfaceContainer,
      child: SafeArea(
        top: false,
        minimum: const EdgeInsets.all(12),
        child: MaxWidth(
          maxWidth: 480,
          child: BlocBuilder<AttemptCubit, AttemptState>(
            builder: (context, state) {
              final button = switch (state) {
                AttemptRecording(:final elapsed) => FilledButton(
                  key: const Key('record-button'),
                  style: FilledButton.styleFrom(backgroundColor: scheme.error, foregroundColor: scheme.onError),
                  onPressed: cubit.stopRecording,
                  child: _ButtonLabel(
                    icon: const Icon(Icons.stop),
                    label: 'Berhenti · ${_clock(elapsed)} / ${_clock(cubit.maxDuration)}',
                  ),
                ),
                AttemptUploading() || AttemptScoring() => FilledButton(
                  key: const Key('record-button'),
                  onPressed: null,
                  child: const _ButtonLabel(
                    icon: SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2)),
                    label: 'Menilai…',
                  ),
                ),
                AttemptIdle() => FilledButton(
                  key: const Key('record-button'),
                  onPressed: cubit.startRecording,
                  child: const _ButtonLabel(icon: Icon(Icons.mic), label: 'Rekam'),
                ),
                AttemptScored() || AttemptFailed() => FilledButton(
                  key: const Key('record-button'),
                  onPressed: () {
                    cubit.reset();
                    cubit.startRecording();
                  },
                  child: const _ButtonLabel(icon: Icon(Icons.refresh), label: 'Coba lagi'),
                ),
              };
              return ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 48, minWidth: double.infinity),
                child: button,
              );
            },
          ),
        ),
      ),
    );
  }
}

/// Icon + label that wraps instead of overflowing at large text sizes on narrow screens.
class _ButtonLabel extends StatelessWidget {
  const _ButtonLabel({required this.icon, required this.label});

  final Widget icon;
  final String label;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 8),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      spacing: 8,
      children: [
        icon,
        Flexible(child: Text(label, textAlign: TextAlign.center)),
      ],
    ),
  );
}
