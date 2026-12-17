import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../data/models.dart';
import '../data/practice_repository.dart';
import 'layout.dart';
import 'practice_home_page.dart';

/// Items of one category, 50 per page.
class CategoryItemsPage extends StatefulWidget {
  const CategoryItemsPage({super.key, required this.kind, required this.category});

  final PronunciationKind kind;
  final String category;

  @override
  State<CategoryItemsPage> createState() => _CategoryItemsPageState();
}

class _CategoryItemsPageState extends State<CategoryItemsPage> {
  final _items = <PracticeItem>[];
  String? _cursor;
  bool _loading = true;
  String? _error;

  @override
  void initState() {
    super.initState();
    _load();
  }

  Future<void> _load() async {
    setState(() {
      _loading = true;
      _error = null;
    });
    try {
      final page = await context.read<PracticeRepository>().items(widget.kind, widget.category, cursor: _cursor);
      if (!mounted) return;
      setState(() {
        _items.addAll(page.items);
        _cursor = page.nextCursor;
        _loading = false;
      });
    } on PracticeFailure catch (f) {
      if (!mounted) return;
      setState(() {
        _error = f.message;
        _loading = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    final Widget body;
    if (_items.isEmpty && _loading) {
      body = const Center(child: CircularProgressIndicator());
    } else if (_items.isEmpty && _error != null) {
      body = LoadError(message: _error!, onRetry: _load);
    } else if (_items.isEmpty) {
      body = const EmptyMessage('Kategori ini belum punya materi.');
    } else {
      body = SafeArea(
        top: false,
        child: MaxWidth(
          maxWidth: kMaxListWidth,
          child: ListView.separated(
            padding: const EdgeInsets.symmetric(vertical: 8),
            itemCount: _items.length + (_cursor != null || _error != null ? 1 : 0),
            separatorBuilder: (_, _) => const Divider(height: 1),
            itemBuilder: (context, i) {
              if (i == _items.length) {
                return Padding(
                  padding: const EdgeInsets.all(16),
                  child: Center(
                    child: _loading
                        ? const CircularProgressIndicator()
                        : OutlinedButton(onPressed: _load, child: Text(_error ?? 'Muat lagi')),
                  ),
                );
              }
              final item = _items[i];
              return ListTile(
                title: Text(item.text, style: Theme.of(context).textTheme.titleMedium),
                subtitle: Text([item.ipa, ?item.meaning].join(' · ')),
                trailing: const Icon(Icons.mic_none),
                onTap: () => context.push('/practice/item', extra: item),
              );
            },
          ),
        ),
      );
    }
    return Scaffold(
      appBar: AppBar(title: Text('${widget.kind.label} · ${widget.category}')),
      body: body,
    );
  }
}
