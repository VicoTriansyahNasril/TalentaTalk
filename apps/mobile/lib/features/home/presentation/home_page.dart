import 'package:flutter/material.dart';
import 'package:go_router/go_router.dart';

import '../../system/presentation/health_badge.dart';

class HomePage extends StatelessWidget {
  const HomePage({super.key});

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      appBar: AppBar(title: const Text('TalentaTalk')),
      body: Center(
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 16,
          children: [
            const HealthBadge(),
            Text('Latihan pengucapan & percakapan segera hadir.', style: Theme.of(context).textTheme.bodyLarge),
            FilledButton(onPressed: () => context.go('/login'), child: const Text('Masuk')),
          ],
        ),
      ),
    );
  }
}
