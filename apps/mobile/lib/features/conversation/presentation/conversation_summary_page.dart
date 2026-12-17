import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/realtime/realtime_client.dart';
import '../../../core/ui/layout.dart';
import '../../practice/presentation/practice_home_page.dart' show LoadError;
import '../data/conversation_repository.dart';
import '../data/models.dart';
import 'conversation_cubit.dart';
import 'turn_bubble.dart';

/// Session report: average WPM, grammar issues and the AI feedback (waits while summarizing).
class ConversationSummaryPage extends StatelessWidget {
  const ConversationSummaryPage({super.key, required this.sessionId});

  final String sessionId;

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) => ConversationCubit(
      repository: context.read<ConversationRepository>(),
      sessionId: sessionId,
      events: RealtimeClient.maybeOf(context)?.events,
    )..load(),
    child: const ConversationSummaryView(),
  );
}

class ConversationSummaryView extends StatelessWidget {
  const ConversationSummaryView({super.key});

  @override
  Widget build(BuildContext context) {
    return BlocBuilder<ConversationCubit, ConversationState>(
      builder: (context, state) {
        final session = state.session;
        return Scaffold(
          appBar: AppBar(title: const Text('Ringkasan sesi')),
          body: switch (session) {
            null when state.phase == ChatPhase.error => LoadError(
              message: state.message ?? 'Gagal memuat ringkasan.',
              onRetry: context.read<ConversationCubit>().load,
            ),
            null => const Center(child: CircularProgressIndicator()),
            ConversationSession(report: null) => const _Waiting(),
            _ => _Report(session: session),
          },
        );
      },
    );
  }
}

class _Waiting extends StatelessWidget {
  const _Waiting();

  @override
  Widget build(BuildContext context) => const SafeArea(
    top: false,
    child: Center(
      child: SingleChildScrollView(
        padding: EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 16,
          children: [
            CircularProgressIndicator(),
            Text('Menyusun ringkasan…', key: Key('summary-waiting'), textAlign: TextAlign.center),
          ],
        ),
      ),
    ),
  );
}

class _Report extends StatelessWidget {
  const _Report({required this.session});
  final ConversationSession session;

  @override
  Widget build(BuildContext context) {
    final report = session.report!;
    final text = Theme.of(context).textTheme;
    final feedback = report.feedback;
    final stats = Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 8,
          children: [
            Text(session.summary.title, style: text.titleLarge),
            Wrap(
              spacing: 24,
              runSpacing: 12,
              children: [
                _Stat(
                  key: const Key('summary-wpm'),
                  label: 'Rata-rata kecepatan',
                  value: report.avgWpm == null ? '–' : '${report.avgWpm!.round()} kata/menit',
                ),
                _Stat(label: 'Jawaban', value: '${report.userTurns} (${report.spokenTurns} lisan)'),
                _Stat(
                  key: const Key('summary-issues'),
                  label: 'Masalah tata bahasa',
                  value: '${report.grammarIssueCount}',
                ),
              ],
            ),
            if (feedback != null && isTestModel(feedback.modelVersion)) const TestModeChip(),
          ],
        ),
      ),
    );
    final feedbackCard = Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: feedback == null
            ? const Text('Umpan balik AI tidak tersedia untuk sesi ini.', key: Key('summary-no-feedback'))
            : Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 8,
                children: [
                  Text('Umpan balik', style: text.titleMedium),
                  Text(feedback.comment, key: const Key('summary-comment')),
                  if (feedback.strengths.isNotEmpty) ...[
                    Text('Kekuatan', style: text.titleSmall),
                    for (final s in feedback.strengths) _Bullet(icon: Icons.thumb_up_alt_outlined, text: s),
                  ],
                  if (feedback.improvements.isNotEmpty) ...[
                    Text('Yang perlu ditingkatkan', style: text.titleSmall),
                    for (final s in feedback.improvements) _Bullet(icon: Icons.trending_up, text: s),
                  ],
                ],
              ),
      ),
    );
    final issues = Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 8,
          children: [
            Text('Catatan tata bahasa', style: text.titleMedium),
            if (report.grammarIssues.isEmpty) const Text('Tidak ada masalah tata bahasa yang ditemukan.'),
            for (final issue in report.grammarIssues)
              _Bullet(
                icon: Icons.edit_note,
                text: issue.excerpt.isEmpty
                    ? issue.message
                    : '"${issue.excerpt}" → "${issue.suggestion}": ${issue.message}',
              ),
          ],
        ),
      ),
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
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 12,
                children: [
                  stats,
                  if (wide)
                    Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      spacing: 12,
                      children: [
                        Expanded(child: feedbackCard),
                        Expanded(child: issues),
                      ],
                    )
                  else ...[
                    feedbackCard,
                    issues,
                  ],
                  Align(
                    alignment: Alignment.centerLeft,
                    child: Wrap(
                      spacing: 8,
                      runSpacing: 8,
                      children: [
                        OutlinedButton(
                          key: const Key('summary-transcript'),
                          onPressed: () => context.push('/conversation/${session.id}'),
                          child: const Text('Lihat percakapan'),
                        ),
                        FilledButton(
                          key: const Key('summary-done'),
                          onPressed: () => context.go('/conversation'),
                          child: const Text('Latihan lagi'),
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),
          );
        },
      ),
    );
  }
}

class _Stat extends StatelessWidget {
  const _Stat({super.key, required this.label, required this.value});
  final String label;
  final String value;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.start,
    mainAxisSize: MainAxisSize.min,
    children: [
      Text(label, style: Theme.of(context).textTheme.labelMedium),
      Text(value, style: Theme.of(context).textTheme.titleMedium),
    ],
  );
}

class _Bullet extends StatelessWidget {
  const _Bullet({required this.icon, required this.text});
  final IconData icon;
  final String text;

  @override
  Widget build(BuildContext context) => Row(
    crossAxisAlignment: CrossAxisAlignment.start,
    spacing: 8,
    children: [
      Icon(icon, size: 18),
      Expanded(child: Text(text)),
    ],
  );
}
