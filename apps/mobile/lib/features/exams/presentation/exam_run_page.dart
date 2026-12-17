import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../practice/presentation/practice_home_page.dart' show LoadError;
import '../../practice/presentation/practice_item_page.dart' show RecorderFactory;
import '../data/exam_repository.dart';
import '../data/models.dart';
import 'exam_run_cubit.dart';

/// Takes an exam or the pre-test: one sentence at a time, then finish.
class ExamRunPage extends StatelessWidget {
  const ExamRunPage({super.key, required this.sessionId});

  final String sessionId;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) => ExamRunCubit(
      repository: context.read<ExamRepository>(),
      recorder: context.read<RecorderFactory>()(),
      sessionId: sessionId,
    )..load(),
    child: const ExamRunView(),
  );
}

class ExamRunView extends StatelessWidget {
  const ExamRunView({super.key});

  @override
  Widget build(BuildContext context) {
    return BlocConsumer<ExamRunCubit, ExamRunState>(
      listenWhen: (a, b) => a.phase != b.phase && b.phase == ExamPhase.finished,
      listener: (context, state) => context.pushReplacement('/exams/result/${context.read<ExamRunCubit>().sessionId}'),
      builder: (context, state) {
        final session = state.session;
        final title = session == null
            ? 'Ujian'
            : session.summary.purpose == ExamPurpose.placement
            ? 'Pre-test'
            : session.summary.title;
        return Scaffold(
          appBar: AppBar(
            title: Text(title, overflow: TextOverflow.ellipsis),
            actions: [
              if (session != null && state.phase == ExamPhase.idle && !state.isLast)
                TextButton(
                  key: const Key('exam-finish-early'),
                  onPressed: () => confirmFinish(context, state),
                  child: const Text('Selesai'),
                ),
            ],
          ),
          body: switch (state.phase) {
            ExamPhase.loading => const Center(child: CircularProgressIndicator()),
            ExamPhase.error => LoadError(
              message: state.message ?? 'Gagal memuat ujian.',
              onRetry: context.read<ExamRunCubit>().load,
            ),
            _ when session == null => const Center(child: CircularProgressIndicator()),
            _ => _Body(state: state),
          },
          bottomNavigationBar: session == null || state.phase == ExamPhase.finished ? null : _RunBar(state: state),
        );
      },
    );
  }
}

class _Body extends StatelessWidget {
  const _Body({required this.state});
  final ExamRunState state;

  @override
  Widget build(BuildContext context) {
    final current = state.current!;
    final text = Theme.of(context).textTheme;
    final progress = Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 8,
      children: [
        Text(
          'Kalimat ${state.index + 1} dari ${state.total} · ${state.answered.length} terekam',
          key: const Key('exam-progress'),
          style: text.titleSmall,
        ),
        LinearProgressIndicator(value: state.total == 0 ? 0 : state.answered.length / state.total),
        _PositionChips(state: state),
      ],
    );
    final sentence = Card(
      child: Padding(
        padding: const EdgeInsets.all(20),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 8,
          children: [
            Text(current.sentence, key: const Key('exam-sentence'), style: text.headlineSmall),
            Text(current.ipa, style: text.titleMedium?.copyWith(color: Theme.of(context).colorScheme.primary)),
          ],
        ),
      ),
    );
    final status = _StatusLine(state: state);
    return SafeArea(
      top: false,
      bottom: false,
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
                          flex: 3,
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            spacing: 16,
                            children: [sentence, status],
                          ),
                        ),
                        Expanded(flex: 2, child: progress),
                      ],
                    )
                  : Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      spacing: 16,
                      children: [progress, sentence, status],
                    ),
            ),
          );
        },
      ),
    );
  }
}

class _PositionChips extends StatelessWidget {
  const _PositionChips({required this.state});
  final ExamRunState state;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<ExamRunCubit>();
    return Wrap(
      spacing: 6,
      runSpacing: 6,
      children: [
        for (final (i, a) in state.session!.answers.indexed)
          ChoiceChip(
            key: Key('position-${a.position}'),
            label: Text('${a.position}'),
            avatar: state.answered.contains(a.position) ? const Icon(Icons.check, size: 16) : null,
            selected: i == state.index,
            onSelected: state.busy ? null : (_) => cubit.goTo(i),
            tooltip: state.answered.contains(a.position) ? 'Kalimat ${a.position}: terekam' : 'Kalimat ${a.position}',
          ),
      ],
    );
  }
}

class _StatusLine extends StatelessWidget {
  const _StatusLine({required this.state});
  final ExamRunState state;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<ExamRunCubit>();
    final text = Theme.of(context).textTheme;
    return switch (state.phase) {
      ExamPhase.recording => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          Text('Merekam… bacakan kalimat sekarang', style: text.titleMedium),
          LinearProgressIndicator(value: state.elapsed.inMilliseconds / cubit.maxDuration.inMilliseconds),
        ],
      ),
      ExamPhase.uploading || ExamPhase.finishing => Row(
        spacing: 12,
        children: [
          const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2)),
          Expanded(child: Text(state.phase == ExamPhase.uploading ? 'Menyimpan jawaban…' : 'Menyelesaikan ujian…')),
        ],
      ),
      _ => Text(
        state.message ??
            (state.currentAnswered
                ? 'Kalimat ini sudah direkam. Rekam ulang bila perlu.'
                : 'Tekan "Rekam", lalu bacakan kalimat di atas. Maksimal ${cubit.maxDuration.inSeconds} detik.'),
        key: const Key('exam-status'),
        style: text.bodyLarge,
      ),
    };
  }
}

/// Finishes the session, asking first when sentences are still unrecorded.
Future<void> confirmFinish(BuildContext context, ExamRunState state) async {
  final cubit = context.read<ExamRunCubit>();
  final open = state.unansweredCount;
  if (open > 0) {
    final ok = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: const Text('Selesaikan ujian?'),
        content: Text('Masih ada $open kalimat yang belum direkam. Kalimat yang dilewati bernilai 0.'),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: const Text('Kembali')),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: const Text('Selesai')),
        ],
      ),
    );
    if (ok != true) return;
  }
  await cubit.finish();
}

/// Record button plus previous/next/finish, above the home indicator.
class _RunBar extends StatelessWidget {
  const _RunBar({required this.state});
  final ExamRunState state;

  String _clock(Duration d) => '${d.inMinutes}:${(d.inSeconds % 60).toString().padLeft(2, '0')}';

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<ExamRunCubit>();
    final scheme = Theme.of(context).colorScheme;
    final recording = state.phase == ExamPhase.recording;
    final record = recording
        ? FilledButton(
            key: const Key('exam-record'),
            style: FilledButton.styleFrom(backgroundColor: scheme.error, foregroundColor: scheme.onError),
            onPressed: cubit.stopRecording,
            child: _Label(icon: Icons.stop, label: 'Berhenti · ${_clock(state.elapsed)}'),
          )
        : FilledButton(
            key: const Key('exam-record'),
            onPressed: state.phase == ExamPhase.idle ? cubit.startRecording : null,
            child: _Label(icon: Icons.mic, label: state.currentAnswered ? 'Rekam ulang' : 'Rekam'),
          );
    final idle = state.phase == ExamPhase.idle;
    return Material(
      elevation: 3,
      color: scheme.surfaceContainer,
      child: SafeArea(
        top: false,
        minimum: const EdgeInsets.all(12),
        child: MaxWidth(
          maxWidth: 560,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: 8,
            children: [
              ConstrainedBox(constraints: const BoxConstraints(minHeight: 48), child: record),
              Row(
                spacing: 8,
                children: [
                  Expanded(
                    child: OutlinedButton(
                      key: const Key('exam-previous'),
                      onPressed: idle && state.index > 0 ? cubit.previous : null,
                      child: const _Label(icon: Icons.chevron_left, label: 'Sebelumnya'),
                    ),
                  ),
                  Expanded(
                    child: state.isLast
                        ? FilledButton.tonal(
                            key: const Key('exam-finish'),
                            onPressed: idle ? () => confirmFinish(context, state) : null,
                            child: const _Label(icon: Icons.done_all, label: 'Selesai'),
                          )
                        : OutlinedButton(
                            key: const Key('exam-next'),
                            onPressed: idle ? cubit.next : null,
                            child: const _Label(icon: Icons.chevron_right, label: 'Berikutnya'),
                          ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ),
    );
  }
}

/// Icon + label that wraps instead of overflowing at large text sizes.
class _Label extends StatelessWidget {
  const _Label({required this.icon, required this.label});
  final IconData icon;
  final String label;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 8),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      spacing: 6,
      children: [
        Icon(icon, size: 18),
        Flexible(child: Text(label, textAlign: TextAlign.center)),
      ],
    ),
  );
}
