import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import 'health_cubit.dart';

class HealthBadge extends StatelessWidget {
  const HealthBadge({super.key});

  @override
  Widget build(BuildContext context) {
    return BlocBuilder<HealthCubit, HealthState>(
      builder: (context, state) => switch (state) {
        HealthChecking() => const Chip(label: Text('Memeriksa API…')),
        HealthOnline(:final version) => Chip(
          avatar: const Icon(Icons.check_circle, color: Colors.green),
          label: Text('API online · v$version'),
        ),
        HealthOffline() => ActionChip(
          avatar: const Icon(Icons.error, color: Colors.red),
          label: const Text('API offline · coba lagi'),
          onPressed: () => context.read<HealthCubit>().check(),
        ),
      },
    );
  }
}
