import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../auth/presentation/auth_bloc.dart';
import '../../exams/data/exam_repository.dart';
import '../../exams/data/models.dart';
import '../../exams/presentation/placement_cubit.dart';
import '../../practice/data/models.dart';
import '../../system/presentation/health_badge.dart';

class HomePage extends StatelessWidget {
  const HomePage({super.key});

  @override
  Widget build(BuildContext context) => BlocProvider(
    create: (context) => PlacementCubit(context.read<ExamRepository>())..load(),
    child: const HomeView(),
  );
}

class HomeView extends StatelessWidget {
  const HomeView({super.key});

  /// Opens [location] and refreshes the pre-test state afterwards.
  static Future<void> open(BuildContext context, String location) async {
    final placement = context.read<PlacementCubit>();
    await context.push(location);
    await placement.load();
  }

  @override
  Widget build(BuildContext context) {
    final state = context.watch<AuthBloc>().state;
    final user = state is Authenticated ? state.user : null;
    final text = Theme.of(context).textTheme;
    return BlocListener<PlacementCubit, PlacementViewState>(
      listener: (context, _) {
        // First visit without a pre-test: show onboarding once.
        if (context.read<PlacementCubit>().takeOnboardingTurn()) open(context, '/onboarding');
      },
      child: Scaffold(
        appBar: AppBar(
          title: const Text('TalentaTalk'),
          actions: [
            IconButton(
              key: const Key('home-profile'),
              tooltip: 'Profil',
              onPressed: () => open(context, '/profile'),
              icon: const Icon(Icons.account_circle),
            ),
            TextButton(
              onPressed: () => context.read<AuthBloc>().add(const LogoutRequested()),
              child: const Text('Keluar'),
            ),
          ],
        ),
        body: SafeArea(
          top: false,
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(16),
            child: MaxWidth(
              maxWidth: kMaxContentWidth,
              child: Column(
                key: const Key('home-content'),
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 16,
                children: [
                  Wrap(
                    spacing: 12,
                    runSpacing: 8,
                    crossAxisAlignment: WrapCrossAlignment.center,
                    children: [
                      if (user != null) Text('Halo, ${user.name}', style: text.headlineSmall),
                      const HealthBadge(),
                    ],
                  ),
                  if (user?.organizationName != null) Text(user!.organizationName!),
                  const _PlacementCard(),
                  ResponsiveColumns(
                    children: [
                      _ActionCard(
                        key: const Key('home-practice'),
                        icon: Icons.record_voice_over,
                        title: 'Latihan pengucapan',
                        subtitle: 'Fonem, kata, dan kalimat dengan umpan balik per fonem.',
                        onTap: () => context.push('/practice'),
                      ),
                      _ActionCard(
                        key: const Key('home-exams'),
                        icon: Icons.assignment,
                        title: 'Ujian pengucapan',
                        subtitle: 'Bacakan satu set kalimat dan lihat hasilnya.',
                        onTap: () => open(context, '/exams'),
                      ),
                      _ActionCard(
                        key: const Key('home-history'),
                        icon: Icons.history,
                        title: 'Riwayat ujian',
                        subtitle: 'Skor, fonem lemah, dan hasil pre-test.',
                        onTap: () => open(context, '/exams/history'),
                      ),
                      _ActionCard(
                        key: const Key('home-activity'),
                        icon: Icons.insights,
                        title: 'Profil & riwayat',
                        subtitle: 'Statistik, aktivitas harian, dan riwayat semua sesi.',
                        onTap: () => open(context, '/profile'),
                      ),
                      _ActionCard(
                        key: const Key('home-conversation'),
                        icon: Icons.forum,
                        title: 'Percakapan & wawancara',
                        subtitle: 'Ngobrol tentang topik profesional atau simulasi wawancara kerja.',
                        onTap: () => open(context, '/conversation'),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

class _ActionCard extends StatelessWidget {
  const _ActionCard({super.key, required this.icon, required this.title, required this.subtitle, this.onTap});

  final IconData icon;
  final String title;
  final String subtitle;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    final enabled = onTap != null;
    // Screen width measured in "text units": small phones at large text scales are compact.
    final compact = MediaQuery.sizeOf(context).width / MediaQuery.textScalerOf(context).scale(1) < 300;
    final iconWidget = Icon(icon, size: 32, color: enabled ? Theme.of(context).colorScheme.primary : null);
    final texts = Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: 4,
      children: [
        Text(title, style: text.titleMedium),
        Text(subtitle, style: text.bodyMedium),
      ],
    );
    return Card(
      clipBehavior: Clip.antiAlias,
      child: InkWell(
        onTap: onTap,
        child: Padding(
          padding: const EdgeInsets.all(16),
          // Narrow screens with large text put the icon above the text (more room per line).
          child: compact
              ? Column(crossAxisAlignment: CrossAxisAlignment.start, spacing: 8, children: [iconWidget, texts])
              : Row(
                  spacing: 16,
                  children: [
                    iconWidget,
                    Expanded(child: texts),
                    if (enabled) const Icon(Icons.chevron_right),
                  ],
                ),
        ),
      ),
    );
  }
}

class _PlacementCard extends StatefulWidget {
  const _PlacementCard();

  @override
  State<_PlacementCard> createState() => _PlacementCardState();
}

class _PlacementCardState extends State<_PlacementCard> {
  bool _starting = false;

  Future<void> _retake() async {
    setState(() => _starting = true);
    try {
      final session = await context.read<ExamRepository>().startPlacement();
      if (mounted) await HomeView.open(context, '/exams/session/${session.id}');
    } on PracticeFailure catch (f) {
      if (mounted) ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(f.message)));
    } finally {
      if (mounted) setState(() => _starting = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return BlocBuilder<PlacementCubit, PlacementViewState>(
      builder: (context, state) {
        final (String title, String body, Widget? action) = switch (state) {
          PlacementLoading() => ('Pre-test', 'Memuat status pre-test…', null),
          PlacementError(:final message) => (
            'Pre-test',
            message,
            TextButton(onPressed: context.read<PlacementCubit>().load, child: const Text('Coba lagi')),
          ),
          PlacementLoaded(:final status) when status.pendingSessionId != null && status.state == PlacementState.none =>
            (
              'Pre-test belum selesai',
              'Lanjutkan pre-test untuk mengetahui level awal Anda.',
              FilledButton(
                key: const Key('placement-continue'),
                onPressed: () => HomeView.open(context, '/exams/session/${status.pendingSessionId}'),
                child: const Text('Lanjutkan'),
              ),
            ),
          PlacementLoaded(:final status) when status.state == PlacementState.none => (
            'Pre-test',
            status.available
                ? 'Ikuti pre-test singkat untuk menentukan level awal Anda.'
                : 'Pre-test belum tersedia di organisasi Anda.',
            status.available
                ? FilledButton(
                    key: const Key('placement-start'),
                    onPressed: () => HomeView.open(context, '/onboarding'),
                    child: const Text('Mulai pre-test'),
                  )
                : null,
          ),
          PlacementLoaded(:final status) => (
            'Level awal: ${status.level?.label ?? '-'}',
            status.state == PlacementState.completed
                ? 'Skor pre-test ${status.score?.toStringAsFixed(0) ?? '-'} / 100.'
                : 'Anda melewati pre-test. Ikuti kapan saja untuk level yang lebih tepat.',
            status.available
                ? OutlinedButton(
                    key: const Key('placement-retake'),
                    onPressed: _starting ? null : _retake,
                    child: Text(status.state == PlacementState.completed ? 'Ulangi pre-test' : 'Ikuti pre-test'),
                  )
                : null,
          ),
        };
        return Card(
          key: const Key('placement-card'),
          color: Theme.of(context).colorScheme.primaryContainer,
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 8,
              children: [
                Text(title, key: const Key('placement-title'), style: text.titleMedium),
                Text(body),
                ?action,
              ],
            ),
          ),
        );
      },
    );
  }
}
