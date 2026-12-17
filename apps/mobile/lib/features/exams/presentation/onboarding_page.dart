import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../practice/data/models.dart';
import '../data/exam_repository.dart';

/// First-run introduction: explains the pre-test, then starts it or skips it for now.
class OnboardingPage extends StatefulWidget {
  const OnboardingPage({super.key});

  @override
  State<OnboardingPage> createState() => _OnboardingPageState();
}

class _OnboardingPageState extends State<OnboardingPage> {
  bool _busy = false;
  String? _error;

  Future<void> _run(Future<void> Function(ExamRepository repo) action) async {
    setState(() {
      _busy = true;
      _error = null;
    });
    try {
      await action(context.read<ExamRepository>());
    } on PracticeFailure catch (f) {
      if (mounted) setState(() => _error = f.message);
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _start() => _run((repo) async {
    final session = await repo.startPlacement();
    if (mounted) context.pushReplacement('/exams/session/${session.id}');
  });

  Future<void> _skip() => _run((repo) async {
    await repo.skipPlacement();
    if (mounted) context.pop(true);
  });

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final steps = [
      (Icons.mic, 'Bacakan beberapa kalimat pendek dalam bahasa Inggris.'),
      (Icons.insights, 'Pengucapan Anda dinilai per fonem.'),
      (Icons.flag, 'Hasilnya menentukan level awal latihan Anda.'),
    ];
    return Scaffold(
      appBar: AppBar(title: const Text('Selamat datang')),
      body: SafeArea(
        top: false,
        bottom: false,
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: MaxWidth(
            maxWidth: kMaxListWidth,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: 16,
              children: [
                Text('Mulai dengan pre-test', style: text.headlineSmall),
                Text(
                  'Pre-test singkat membantu kami menyesuaikan latihan dengan kemampuan Anda. '
                  'Siapkan tempat yang tenang; waktunya sekitar 5 menit.',
                  style: text.bodyLarge,
                ),
                for (final (icon, label) in steps)
                  Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: 12,
                    children: [
                      Icon(icon, color: Theme.of(context).colorScheme.primary),
                      Expanded(child: Text(label, style: text.bodyLarge)),
                    ],
                  ),
                if (_error != null)
                  Text(
                    _error!,
                    key: const Key('onboarding-error'),
                    style: TextStyle(color: Theme.of(context).colorScheme.error),
                  ),
              ],
            ),
          ),
        ),
      ),
      bottomNavigationBar: BottomActions(
        children: [
          FilledButton(
            key: const Key('start-pretest'),
            onPressed: _busy ? null : _start,
            child: const Text('Mulai pre-test'),
          ),
          TextButton(key: const Key('skip-pretest'), onPressed: _busy ? null : _skip, child: const Text('Lewati dulu')),
        ],
      ),
    );
  }
}

/// Bottom action area above the home indicator / gesture bar; buttons stretch and stack.
class BottomActions extends StatelessWidget {
  const BottomActions({super.key, required this.children});

  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    return Material(
      elevation: 3,
      color: scheme.surfaceContainer,
      child: SafeArea(
        top: false,
        minimum: const EdgeInsets.all(12),
        child: MaxWidth(
          maxWidth: 480,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: 8,
            children: [
              for (final c in children) ConstrainedBox(constraints: const BoxConstraints(minHeight: 48), child: c),
            ],
          ),
        ),
      ),
    );
  }
}
