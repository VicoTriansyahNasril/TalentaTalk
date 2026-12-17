import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../practice/data/models.dart';
import '../../practice/presentation/practice_home_page.dart' show EmptyMessage, LoadError;
import '../data/exam_repository.dart';
import '../data/models.dart';

/// Active exam sets; tapping one starts (or resumes) a session.
class ExamListPage extends StatefulWidget {
  const ExamListPage({super.key});

  @override
  State<ExamListPage> createState() => _ExamListPageState();
}

class _ExamListPageState extends State<ExamListPage> {
  late Future<List<ExamSetSummary>> _future = context.read<ExamRepository>().examSets();
  String? _starting;

  Future<void> _start(ExamSetSummary set) async {
    setState(() => _starting = set.id);
    try {
      final session = await context.read<ExamRepository>().start(set.id);
      if (mounted) await context.push('/exams/session/${session.id}');
    } on PracticeFailure catch (f) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(f.message)));
    } finally {
      if (mounted) setState(() => _starting = null);
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(
        title: const Text('Ujian Pengucapan'),
        actions: [
          IconButton(
            tooltip: 'Riwayat',
            icon: const Icon(Icons.history),
            onPressed: () => context.push('/exams/history'),
          ),
        ],
      ),
      body: FutureBuilder<List<ExamSetSummary>>(
        future: _future,
        builder: (context, snap) {
          if (snap.connectionState != ConnectionState.done) return const Center(child: CircularProgressIndicator());
          if (snap.hasError) {
            final message = snap.error is PracticeFailure ? (snap.error! as PracticeFailure).message : 'Gagal memuat.';
            return LoadError(
              message: message,
              onRetry: () => setState(() => _future = context.read<ExamRepository>().examSets()),
            );
          }
          final sets = snap.data!;
          if (sets.isEmpty) return const EmptyMessage('Belum ada ujian yang tersedia.');
          return SafeArea(
            top: false,
            child: MaxWidth(
              maxWidth: kMaxListWidth,
              child: ListView.separated(
                padding: const EdgeInsets.symmetric(vertical: 8),
                itemCount: sets.length,
                separatorBuilder: (_, _) => const Divider(height: 1),
                itemBuilder: (context, i) {
                  final set = sets[i];
                  return ListTile(
                    key: Key('exam-set-${set.id}'),
                    title: Text(set.title, style: Theme.of(context).textTheme.titleMedium),
                    subtitle: Text('${set.category} · ${set.itemCount} kalimat'),
                    trailing: _starting == set.id
                        ? const SizedBox.square(dimension: 20, child: CircularProgressIndicator(strokeWidth: 2))
                        : const Icon(Icons.chevron_right),
                    onTap: _starting == null ? () => _start(set) : null,
                  );
                },
              ),
            ),
          );
        },
      ),
    );
  }
}
