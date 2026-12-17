import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../../../core/ui/layout.dart';
import '../../auth/presentation/auth_bloc.dart';
import '../../system/presentation/health_badge.dart';

class HomePage extends StatelessWidget {
  const HomePage({super.key});

  @override
  Widget build(BuildContext context) {
    final state = context.watch<AuthBloc>().state;
    final user = state is Authenticated ? state.user : null;
    return Scaffold(
      appBar: AppBar(
        title: const Text('TalentaTalk'),
        actions: [
          TextButton(
            onPressed: () => context.read<AuthBloc>().add(const LogoutRequested()),
            child: const Text('Keluar'),
          ),
        ],
      ),
      body: SafeArea(
        child: Center(
          child: SingleChildScrollView(
            padding: const EdgeInsets.all(24),
            child: MaxWidth(
              maxWidth: kMaxListWidth,
              child: Column(
                key: const Key('home-content'),
                mainAxisSize: MainAxisSize.min,
                spacing: 16,
                children: [
                  if (user != null) Text('Halo, ${user.name}', style: Theme.of(context).textTheme.headlineSmall),
                  if (user?.organizationName != null) Text(user!.organizationName!),
                  const HealthBadge(),
                  FilledButton.icon(
                    onPressed: () => context.push('/practice'),
                    icon: const Icon(Icons.record_voice_over),
                    label: const Text('Latihan pengucapan'),
                  ),
                  Text('Percakapan & wawancara segera hadir.', style: Theme.of(context).textTheme.bodyLarge),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
