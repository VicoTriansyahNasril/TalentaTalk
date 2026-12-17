import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../practice/data/models.dart';
import '../../practice/presentation/practice_home_page.dart' show EmptyMessage, LoadError;
import '../data/models.dart';
import '../data/progress_repository.dart';

/// Practice attempts, exams, pre-tests, conversations and interviews in one list, newest first.
class HistoryPage extends StatefulWidget {
  const HistoryPage({super.key});

  @override
  State<HistoryPage> createState() => _HistoryPageState();
}

class _HistoryPageState extends State<HistoryPage> {
  final _items = <HistoryItem>[];
  HistoryKind? _kind;
  String? _cursor;
  bool _loading = true;
  bool _hasMore = false;
  String? _error;
  int _request = 0;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load({bool more = false}) async {
    final request = ++_request;
    setState(() {
      _loading = true;
      _error = null;
      if (!more) _items.clear();
    });
    try {
      final page = await context.read<ProgressRepository>().history(cursor: more ? _cursor : null, kind: _kind);
      // A newer request (filter changed) wins.
      if (!mounted || request != _request) return;
      setState(() {
        _items.addAll(page.items);
        _cursor = page.nextCursor;
        _hasMore = page.nextCursor != null;
      });
    } on PracticeFailure catch (f) {
      if (mounted && request == _request) setState(() => _error = f.message);
    } finally {
      if (mounted && request == _request) setState(() => _loading = false);
    }
  }

  void _filter(HistoryKind? kind) {
    if (kind == _kind) return;
    _kind = kind;
    _load();
  }

  static String _date(DateTime d) {
    final l = d.toLocal();
    return '${l.day.toString().padLeft(2, '0')}/${l.month.toString().padLeft(2, '0')}/${l.year} '
        '${l.hour.toString().padLeft(2, '0')}:${l.minute.toString().padLeft(2, '0')}';
  }

  static IconData _icon(HistoryKind k) => switch (k) {
    HistoryKind.practice => Icons.record_voice_over,
    HistoryKind.exam => Icons.assignment,
    HistoryKind.placement => Icons.flag,
    HistoryKind.conversation => Icons.forum,
    HistoryKind.interview => Icons.work_outline,
  };

  Widget _filters() => SingleChildScrollView(
    key: const Key('history-filters'),
    scrollDirection: Axis.horizontal,
    padding: const EdgeInsets.fromLTRB(12, 8, 12, 8),
    child: Row(
      spacing: 8,
      children: [
        ChoiceChip(
          key: const Key('filter-all'),
          label: const Text('Semua'),
          selected: _kind == null,
          onSelected: (_) => _filter(null),
        ),
        for (final k in HistoryKind.values)
          ChoiceChip(
            key: Key('filter-${k.name}'),
            label: Text(k.label),
            selected: _kind == k,
            onSelected: (_) => _filter(k),
          ),
      ],
    ),
  );

  Widget _tile(HistoryItem item) {
    final location = item.location;
    final value = item.score != null
        ? '${item.score!.toStringAsFixed(0)} / 100'
        : item.wpm != null
        ? '${item.wpm!.round()} kpm'
        : item.statusLabel;
    return ListTile(
      key: Key('history-item-${item.id}'),
      leading: Icon(_icon(item.kind)),
      title: Text(item.title, maxLines: 2, overflow: TextOverflow.ellipsis),
      subtitle: Text(
        [
          item.kind.label,
          _date(item.at),
          if (item.level != null) 'Level ${item.level!.label}',
          if (item.score != null || item.wpm != null) item.statusLabel,
        ].join(' · '),
      ),
      trailing: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 110),
        child: Text(value, textAlign: TextAlign.end, style: Theme.of(context).textTheme.labelLarge),
      ),
      onTap: location == null ? null : () => context.push(location),
    );
  }

  @override
  Widget build(BuildContext context) {
    final Widget list;
    if (_loading && _items.isEmpty) {
      list = const Center(child: CircularProgressIndicator());
    } else if (_error != null && _items.isEmpty) {
      list = LoadError(message: _error!, onRetry: _load);
    } else if (_items.isEmpty) {
      list = const EmptyMessage('Belum ada riwayat.');
    } else {
      list = ListView.separated(
        key: const Key('history-list'),
        padding: const EdgeInsets.only(bottom: 8),
        itemCount: _items.length + (_hasMore ? 1 : 0),
        separatorBuilder: (_, _) => const Divider(height: 1),
        itemBuilder: (context, i) => i == _items.length
            ? Padding(
                padding: const EdgeInsets.all(12),
                child: OutlinedButton(
                  key: const Key('history-more'),
                  onPressed: _loading ? null : () => _load(more: true),
                  child: const Text('Muat lagi'),
                ),
              )
            : _tile(_items[i]),
      );
    }
    return Scaffold(
      appBar: AppBar(title: const Text('Riwayat')),
      body: SafeArea(
        top: false,
        child: MaxWidth(
          maxWidth: kMaxListWidth,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _filters(),
              Expanded(child: list),
            ],
          ),
        ),
      ),
    );
  }
}
