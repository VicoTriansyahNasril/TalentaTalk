import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../exams/data/exam_repository.dart';
import '../../exams/data/models.dart' show Level;
import '../../practice/data/models.dart';
import '../../practice/presentation/practice_home_page.dart' show EmptyMessage, LoadError;
import '../data/conversation_repository.dart';
import '../data/models.dart';

/// Pick a topic (filtered by level, default = the talent's placement level) or start a mock interview.
class ConversationHomePage extends StatefulWidget {
  const ConversationHomePage({super.key});

  @override
  State<ConversationHomePage> createState() => _ConversationHomePageState();
}

class _ConversationHomePageState extends State<ConversationHomePage> {
  Level? _level;
  late Future<List<ConversationTopic>> _topics = _load();
  String? _starting;

  Future<List<ConversationTopic>> _load() async {
    if (_level == null) {
      try {
        final placement = await context.read<ExamRepository>().placement();
        _level = placement.level;
      } on PracticeFailure {
        // Without a placement the list shows every level.
      }
    }
    if (!mounted) return const [];
    return context.read<ConversationRepository>().topics(level: _level);
  }

  void _setLevel(Level? level) => setState(() {
    _level = level;
    _topics = context.read<ConversationRepository>().topics(level: level);
  });

  Future<void> _start(ConversationKind kind, {String? topicId}) async {
    setState(() => _starting = topicId ?? kind.name);
    try {
      final session = await context.read<ConversationRepository>().start(kind, topicId: topicId);
      if (mounted) await context.push('/conversation/${session.id}');
    } on PracticeFailure catch (f) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(f.message)));
    } finally {
      if (mounted) setState(() => _starting = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final interview = Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          spacing: 8,
          children: [
            Text('Simulasi wawancara', style: text.titleMedium),
            const Text('Jawab pertanyaan wawancara kerja dalam bahasa Inggris, lalu dapatkan umpan balik.'),
            Align(
              alignment: Alignment.centerLeft,
              child: FilledButton.icon(
                key: const Key('start-interview'),
                onPressed: _starting == null ? () => _start(ConversationKind.interview) : null,
                icon: _starting == ConversationKind.interview.name
                    ? const SizedBox.square(dimension: 18, child: CircularProgressIndicator(strokeWidth: 2))
                    : const Icon(Icons.work_outline),
                label: const Text('Mulai wawancara'),
              ),
            ),
          ],
        ),
      ),
    );
    final levels = Wrap(
      spacing: 8,
      runSpacing: 8,
      children: [
        ChoiceChip(
          key: const Key('level-all'),
          label: const Text('Semua'),
          selected: _level == null,
          onSelected: (_) => _setLevel(null),
        ),
        for (final l in Level.values)
          ChoiceChip(
            key: Key('level-${l.name}'),
            label: Text(l.label),
            selected: _level == l,
            onSelected: (_) => _setLevel(l),
          ),
      ],
    );
    return Scaffold(
      appBar: AppBar(title: const Text('Percakapan & Wawancara')),
      body: SafeArea(
        top: false,
        child: FutureBuilder<List<ConversationTopic>>(
          future: _topics,
          builder: (context, snap) {
            final Widget topics;
            if (snap.connectionState != ConnectionState.done) {
              topics = const Padding(
                padding: EdgeInsets.all(24),
                child: Center(child: CircularProgressIndicator()),
              );
            } else if (snap.hasError) {
              final message = snap.error is PracticeFailure
                  ? (snap.error! as PracticeFailure).message
                  : 'Gagal memuat.';
              topics = LoadError(message: message, onRetry: () => _setLevel(_level));
            } else if (snap.data!.isEmpty) {
              topics = const EmptyMessage('Belum ada topik untuk level ini.');
            } else {
              topics = ResponsiveColumns(
                spacing: 8,
                children: [
                  for (final t in snap.data!)
                    Card(
                      key: Key('topic-${t.id}'),
                      margin: EdgeInsets.zero,
                      child: ListTile(
                        title: Text(t.title, style: text.titleMedium),
                        subtitle: Text(
                          [t.level.label, if (t.description != null) t.description!].join(' · '),
                          maxLines: 3,
                          overflow: TextOverflow.ellipsis,
                        ),
                        trailing: _starting == t.id
                            ? const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2))
                            : const Icon(Icons.chevron_right),
                        onTap: _starting == null ? () => _start(ConversationKind.conversation, topicId: t.id) : null,
                      ),
                    ),
                ],
              );
            }
            return SingleChildScrollView(
              padding: const EdgeInsets.all(16),
              child: MaxWidth(
                maxWidth: kMaxContentWidth,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  spacing: 16,
                  children: [
                    interview,
                    Text('Topik percakapan', style: text.titleMedium),
                    levels,
                    topics,
                  ],
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}
