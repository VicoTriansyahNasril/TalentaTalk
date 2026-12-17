import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../practice/data/models.dart';
import '../../practice/presentation/practice_home_page.dart' show EmptyMessage, LoadError;
import '../data/exam_repository.dart';
import '../data/models.dart';

/// All own exam and pre-test sessions, newest first.
class ExamHistoryPage extends StatefulWidget {
  const ExamHistoryPage({super.key});

  @override
  State<ExamHistoryPage> createState() => _ExamHistoryPageState();
}

class _ExamHistoryPageState extends State<ExamHistoryPage> {
  final _items = <ExamSessionSummary>[];
  String? _cursor;
  bool _loading = true;
  bool _hasMore = false;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load({bool more = false}) async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final page = await context.read<ExamRepository>().history(cursor: more ? _cursor : null);
      if (!mounted) return;
      setState(() {
        if (!more) _items.clear();
        _items.addAll(page.items);
        _cursor = page.nextCursor;
        _hasMore = page.nextCursor != null;
      });
    } on PracticeFailure catch (f) {
      if (mounted) setState(() => _error = f.message);
    } finally {
      if (mounted) setState(() => _loading = false);
    }
  }

  String _date(DateTime d) {
    final l = d.toLocal();
    return '${l.day.toString().padLeft(2, '0')}/${l.month.toString().padLeft(2, '0')}/${l.year}';
  }

  @override
  Widget build(BuildContext context) {
    final Widget body;
    if (_loading && _items.isEmpty) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_error != null && _items.isEmpty) {
      body = LoadError(message: _error!, onRetry: _load);
    } else if (_items.isEmpty) {
      body = const EmptyMessage('Belum ada riwayat ujian.');
    } else {
      body = SafeArea(
        top: false,
        child: MaxWidth(
          maxWidth: kMaxListWidth,
          child: ListView.separated(
            padding: const EdgeInsets.symmetric(vertical: 8),
            itemCount: _items.length + (_hasMore ? 1 : 0),
            separatorBuilder: (_, _) => const Divider(height: 1),
            itemBuilder: (context, i) {
              if (i == _items.length) {
                return Padding(
                  padding: const EdgeInsets.all(12),
                  child: OutlinedButton(
                    onPressed: _loading ? null : () => _load(more: true),
                    child: const Text('Muat lagi'),
                  ),
                );
              }
              final s = _items[i];
              final status = switch (s.status) {
                SessionStatus.inProgress => 'Berjalan · ${s.answeredCount}/${s.itemCount}',
                SessionStatus.scoring => 'Dinilai…',
                SessionStatus.completed => s.score == null ? 'Tidak dinilai' : '${s.score!.toStringAsFixed(0)} / 100',
              };
              return ListTile(
                key: Key('history-${s.id}'),
                title: Text(s.purpose == ExamPurpose.placement ? 'Pre-test' : s.title),
                subtitle: Text(
                  [s.purpose.label, _date(s.startedAt), if (s.level != null) 'Level ${s.level!.label}'].join(' · '),
                ),
                trailing: ConstrainedBox(
                  constraints: const BoxConstraints(maxWidth: 120),
                  child: Text(status, textAlign: TextAlign.end, style: Theme.of(context).textTheme.labelLarge),
                ),
                onTap: () => context.push(
                  s.status == SessionStatus.inProgress ? '/exams/session/${s.id}' : '/exams/result/${s.id}',
                ),
              );
            },
          ),
        ),
      );
    }
    return Scaffold(
      appBar: AppBar(title: const Text('Riwayat Ujian')),
      body: body,
    );
  }
}
