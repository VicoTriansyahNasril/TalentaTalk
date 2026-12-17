import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/realtime/realtime_client.dart';
import '../../../core/ui/layout.dart';
import '../../practice/presentation/phoneme_feedback.dart';
import '../../practice/presentation/practice_home_page.dart' show LoadError;
import '../data/exam_repository.dart';
import '../data/models.dart';
import 'exam_result_cubit.dart';
import 'weak_phonemes.dart';

/// Score, starting level (pre-test), weak phonemes and per-sentence feedback of one session.
class ExamResultPage extends StatelessWidget {
  const ExamResultPage({super.key, required this.sessionId});

  final String sessionId;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) {
      final realtime = RealtimeClient.maybeOf(context);
      return ExamResultCubit(
        repository: context.read<ExamRepository>(),
        sessionId: sessionId,
        events: realtime?.events,
        pollInterval: Duration(seconds: realtime == null ? 2 : 5),
        maxPolls: realtime == null ? 90 : 36,
      )..load();
    },
    child: const ExamResultView(),
  );
}

class ExamResultView extends StatelessWidget {
  const ExamResultView({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('Hasil')),
      body: BlocBuilder<ExamResultCubit, ExamResultState>(
        builder: (context, state) => switch (state) {
          ResultLoading() => const Center(child: CircularProgressIndicator()),
          ResultError(:final message) => LoadError(message: message, onRetry: context.read<ExamResultCubit>().load),
          ResultWaiting(:final session) => _Waiting(session: session),
          ResultReady(:final session) => _Result(session: session),
        },
      ),
    );
  }
}

class _Waiting extends StatelessWidget {
  const _Waiting({required this.session});
  final ExamSession session;

  @override
  Widget build(BuildContext context) => SafeArea(
    child: Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 16,
          children: [
            const CircularProgressIndicator(),
            Text(
              'Menilai jawaban Anda…',
              key: const Key('result-waiting'),
              style: Theme.of(context).textTheme.titleMedium,
              textAlign: TextAlign.center,
            ),
            Text(
              '${session.answers.where((a) => a.outcome == AnswerOutcome.scored || a.outcome == AnswerOutcome.failed).length} dari '
              '${session.answers.where((a) => a.answered).length} jawaban selesai dinilai.',
              textAlign: TextAlign.center,
            ),
          ],
        ),
      ),
    ),
  );
}

class _Result extends StatelessWidget {
  const _Result({required this.session});
  final ExamSession session;

  @override
  Widget build(BuildContext context) {
    final result = session.result!;
    final summary = _SummaryCard(session: session, result: result);
    final weak = Card(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 12,
          children: [
            Text('Fonem yang perlu dilatih', style: Theme.of(context).textTheme.titleMedium),
            WeakPhonemes(phonemes: result.weakPhonemes),
          ],
        ),
      ),
    );
    final items = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 12,
      children: [
        Text('Per kalimat', style: Theme.of(context).textTheme.titleMedium),
        for (final a in session.answers) _AnswerCard(answer: a),
      ],
    );
    return SafeArea(
      top: false,
      child: LayoutBuilder(
        builder: (context, box) {
          final wide = box.maxWidth >= kTwoPaneBreakpoint;
          return SingleChildScrollView(
            padding: const EdgeInsets.all(16),
            child: MaxWidth(
              maxWidth: kMaxContentWidth,
              child: wide
                  ? Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: 24,
                      children: [
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            spacing: 16,
                            children: [summary, weak],
                          ),
                        ),
                        Expanded(child: items),
                      ],
                    )
                  : Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: 16,
                      children: [summary, weak, items],
                    ),
            ),
          );
        },
      ),
    );
  }
}

class _SummaryCard extends StatelessWidget {
  const _SummaryCard({required this.session, required this.result});
  final ExamSession session;
  final ExamResult result;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final score = result.score;
    final placement = session.summary.purpose == ExamPurpose.placement;
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 8,
          children: [
            Text(placement ? 'Pre-test' : session.summary.title, style: text.titleMedium),
            if (score == null)
              const Text('Jawaban tidak dapat dinilai. Coba ulangi di tempat yang lebih tenang.')
            else ...[
              Wrap(
                crossAxisAlignment: WrapCrossAlignment.end,
                spacing: 8,
                children: [
                  Text(score.toStringAsFixed(0), key: const Key('exam-score'), style: text.displayMedium),
                  Padding(
                    padding: const EdgeInsets.only(bottom: 8),
                    child: Text('/ 100', style: text.titleMedium),
                  ),
                ],
              ),
              Text(verdictFor(score), style: text.titleMedium),
            ],
            if (result.level != null)
              Text(
                'Level awal Anda: ${result.level!.label}',
                key: const Key('placement-level'),
                style: text.titleMedium?.copyWith(color: Theme.of(context).colorScheme.primary),
              ),
            Text('${result.scored} dinilai · ${result.skipped} dilewati · ${result.failed} gagal dinilai'),
            if (session.hasPlaceholderScores)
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

class _AnswerCard extends StatelessWidget {
  const _AnswerCard({required this.answer});
  final ExamAnswer answer;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final attempt = answer.attempt;
    final trailing = switch (answer.outcome) {
      AnswerOutcome.scored => '${(attempt?.score ?? 0).toStringAsFixed(0)} / 100',
      AnswerOutcome.unanswered => 'Dilewati',
      AnswerOutcome.failed => 'Gagal dinilai',
      AnswerOutcome.pending => 'Dinilai…',
    };
    return Card(
      key: Key('answer-${answer.position}'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 8,
          children: [
            Wrap(
              spacing: 8,
              runSpacing: 4,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Text('${answer.position}. ${answer.sentence}', style: text.titleSmall),
                Text(trailing, style: text.labelLarge?.copyWith(color: Theme.of(context).colorScheme.primary)),
              ],
            ),
            if (answer.outcome == AnswerOutcome.scored && attempt != null) PhonemeFeedback(phonemes: attempt.phonemes),
            if (answer.outcome == AnswerOutcome.failed && attempt != null) Text(attempt.errorMessage),
          ],
        ),
      ),
    );
  }
}
