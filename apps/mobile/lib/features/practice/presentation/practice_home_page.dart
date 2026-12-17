import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../data/models.dart';
import '../data/practice_repository.dart';
import 'layout.dart';

/// Practice entry: one tab per kind, each listing its categories.
class PracticeHomePage extends StatelessWidget {
  const PracticeHomePage({super.key});

  @override
  Widget build(BuildContext context) {
    return DefaultTabController(
      length: PronunciationKind.values.length,
      child: Scaffold(
        appBar: AppBar(
          title: const Text('Latihan Pengucapan'),
          bottom: TabBar(tabs: [for (final k in PronunciationKind.values) Tab(text: k.label)]),
        ),
        body: TabBarView(children: [for (final k in PronunciationKind.values) _CategoryList(kind: k)]),
      ),
    );
  }
}

class _CategoryList extends StatefulWidget {
  const _CategoryList({required this.kind});
  final PronunciationKind kind;

  @override
  State<_CategoryList> createState() => _CategoryListState();
}

class _CategoryListState extends State<_CategoryList> with AutomaticKeepAliveClientMixin {
  late Future<List<CategorySummary>> _future = _load();

  Future<List<CategorySummary>> _load() => context.read<PracticeRepository>().categories(widget.kind);

  @override
  bool get wantKeepAlive => true;

  @override
  Widget build(BuildContext context) {
    super.build(context);
    return FutureBuilder<List<CategorySummary>>(
      future: _future,
      builder: (context, snap) {
        if (snap.connectionState != ConnectionState.done) {
          return const Center(child: CircularProgressIndicator());
        }
        if (snap.hasError) {
          final message = snap.error is PracticeFailure
              ? (snap.error! as PracticeFailure).message
              : 'Gagal memuat kategori.';
          return LoadError(message: message, onRetry: () => setState(() => _future = _load()));
        }
        final categories = snap.data!;
        if (categories.isEmpty) {
          return const EmptyMessage('Belum ada materi untuk jenis ini.');
        }
        return SafeArea(
          top: false,
          child: MaxWidth(
            maxWidth: kMaxListWidth,
            child: ListView.separated(
              padding: const EdgeInsets.symmetric(vertical: 8),
              itemCount: categories.length,
              separatorBuilder: (_, _) => const Divider(height: 1),
              itemBuilder: (context, i) {
                final c = categories[i];
                return ListTile(
                  title: Text(c.category, style: Theme.of(context).textTheme.titleMedium),
                  subtitle: Text('${c.itemCount} materi'),
                  trailing: const Icon(Icons.chevron_right),
                  onTap: () => context.push('/practice/${c.kind.name}/${Uri.encodeComponent(c.category)}'),
                );
              },
            ),
          ),
        );
      },
    );
  }
}

/// Error text with a retry button, scrollable so large text never overflows.
class LoadError extends StatelessWidget {
  const LoadError({super.key, required this.message, required this.onRetry});

  final String message;
  final VoidCallback onRetry;

  @override
  Widget build(BuildContext context) => SafeArea(
    top: false,
    child: Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 12,
          children: [
            Text(message, textAlign: TextAlign.center),
            OutlinedButton(onPressed: onRetry, child: const Text('Coba lagi')),
          ],
        ),
      ),
    ),
  );
}

class EmptyMessage extends StatelessWidget {
  const EmptyMessage(this.message, {super.key});
  final String message;

  @override
  Widget build(BuildContext context) => Center(
    child: SingleChildScrollView(
      padding: const EdgeInsets.all(24),
      child: Text(message, textAlign: TextAlign.center),
    ),
  );
}
