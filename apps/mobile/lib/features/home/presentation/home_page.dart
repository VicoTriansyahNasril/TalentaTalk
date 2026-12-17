import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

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
      body: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 16,
          children: [
            if (user != null) Text('Halo, ${user.name}', style: Theme.of(context).textTheme.headlineSmall),
            if (user?.organizationName != null) Text(user!.organizationName!),
            const HealthBadge(),
            Text('Latihan pengucapan & percakapan segera hadir.', style: Theme.of(context).textTheme.bodyLarge),
          ],
        ),
      ),
    );
  }
}
