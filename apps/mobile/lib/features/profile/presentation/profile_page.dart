import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../auth/presentation/auth_bloc.dart';
import '../../practice/data/models.dart';
import '../../practice/presentation/practice_home_page.dart' show LoadError;
import '../data/models.dart';
import '../data/progress_repository.dart';
import 'activity_bars.dart';

/// Own statistics (scores, speaking speed, activity, level) plus account info and logout.
class ProfilePage extends StatefulWidget {
  const ProfilePage({super.key});

  @override
  State<ProfilePage> createState() => _ProfilePageState();
}

class _ProfilePageState extends State<ProfilePage> {
  late Future<ProgressStats> _stats = context.read<ProgressRepository>().progress();

  void _reload() {
    final next = context.read<ProgressRepository>().progress();
    setState(() {
      _stats = next;
    });
  }

  @override
  Widget build(BuildContext context) {
    final auth = context.watch<AuthBloc>().state;
    final user = auth is Authenticated ? auth.user : null;
    final text = Theme.of(context).textTheme;
    return Scaffold(
      appBar: AppBar(title: const Text('Profil')),
      body: FutureBuilder<ProgressStats>(
        future: _stats,
        builder: (context, snap) {
          if (snap.connectionState != ConnectionState.done) {
            return const Center(child: CircularProgressIndicator());
          }
          if (snap.hasError) {
            final error = snap.error;
            return LoadError(
              message: error is PracticeFailure ? error.message : 'Gagal memuat statistik.',
              onRetry: _reload,
            );
          }
          final s = snap.data!;
          return SafeArea(
            top: false,
            child: RefreshIndicator(
              onRefresh: () async {
                _reload();
                await _stats;
              },
              child: SingleChildScrollView(
                physics: const AlwaysScrollableScrollPhysics(),
                padding: const EdgeInsets.all(16),
                child: MaxWidth(
                  maxWidth: kMaxContentWidth,
                  child: Column(
                    key: const Key('profile-content'),
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: 16,
                    children: [
                      if (user != null)
                        Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          spacing: 2,
                          children: [
                            Text(user.name, style: text.headlineSmall),
                            Text(user.email, style: text.bodyMedium),
                            if (user.organizationName != null) Text(user.organizationName!, style: text.bodyMedium),
                          ],
                        ),
                      ResponsiveColumns(
                        spacing: 12,
                        children: [
                          _StatCard(
                            key: const Key('stat-level'),
                            icon: Icons.flag,
                            label: 'Level awal',
                            value: switch (s.placementStatus) {
                              'none' => 'Belum ada',
                              _ => s.placementLevel?.label ?? '-',
                            },
                            detail: switch (s.placementStatus) {
                              'completed' => 'Skor pre-test ${s.placementScore?.toStringAsFixed(0) ?? '-'}',
                              'skipped' => 'Pre-test dilewati',
                              _ => 'Ikuti pre-test dari beranda',
                            },
                          ),
                          _StatCard(
                            key: const Key('stat-practice'),
                            icon: Icons.record_voice_over,
                            label: 'Rata-rata latihan',
                            value: _score(s.practiceAverage),
                            detail: '${s.practiceScored} latihan dinilai · terbaik ${_score(s.practiceBest)}',
                          ),
                          _StatCard(
                            key: const Key('stat-exams'),
                            icon: Icons.assignment,
                            label: 'Rata-rata ujian',
                            value: _score(s.examsAverage),
                            detail: '${s.examsCompleted} ujian selesai · terakhir ${_score(s.examsLatest)}',
                          ),
                          _StatCard(
                            key: const Key('stat-wpm'),
                            icon: Icons.speed,
                            label: 'Kecepatan bicara',
                            value: s.averageWpm == null ? '-' : '${s.averageWpm!.round()} kata/menit',
                            detail: '${s.conversations} percakapan · ${s.interviews} wawancara',
                          ),
                        ],
                      ),
                      Card(
                        key: const Key('stat-activity'),
                        margin: EdgeInsets.zero,
                        child: Padding(
                          padding: const EdgeInsets.all(16),
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.stretch,
                            spacing: 8,
                            children: [
                              Text('Aktivitas 14 hari terakhir', style: text.titleMedium),
                              Text(
                                '${s.activeDays30} hari aktif dalam 30 hari · beruntun ${s.streakDays} hari',
                                key: const Key('activity-summary'),
                              ),
                              ActivityBars(days: s.daily),
                            ],
                          ),
                        ),
                      ),
                      OutlinedButton.icon(
                        key: const Key('profile-history'),
                        onPressed: () => context.push('/history'),
                        icon: const Icon(Icons.history),
                        label: const Text('Riwayat semua sesi'),
                      ),
                      TextButton.icon(
                        key: const Key('profile-logout'),
                        onPressed: () => context.read<AuthBloc>().add(const LogoutRequested()),
                        icon: const Icon(Icons.logout),
                        label: const Text('Keluar'),
                      ),
                    ],
                  ),
                ),
              ),
            ),
          );
        },
      ),
    );
  }

  static String _score(double? v) => v == null ? '-' : v.toStringAsFixed(1);
}

class _StatCard extends StatelessWidget {
  const _StatCard({super.key, required this.icon, required this.label, required this.value, required this.detail});

  final IconData icon;
  final String label;
  final String value;
  final String detail;

  @override
  Widget build(BuildContext context) {
    final text = Theme.of(context).textTheme;
    return Card(
      margin: EdgeInsets.zero,
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 12,
          children: [
            Icon(icon, color: Theme.of(context).colorScheme.primary),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 2,
                children: [
                  Text(label, style: text.labelLarge),
                  Text(value, style: text.titleLarge),
                  Text(detail, style: text.bodySmall),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}
