import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../features/system/data/health_repository.dart';
import '../features/system/presentation/health_cubit.dart';
import 'router.dart';

class TalentaTalkApp extends StatefulWidget {
  const TalentaTalkApp({super.key, required this.healthRepository});

  final HealthRepository healthRepository;

  @override
  State<TalentaTalkApp> createState() => _TalentaTalkAppState();
}

class _TalentaTalkAppState extends State<TalentaTalkApp> {
  late final GoRouter _router = createRouter();

  @override
  Widget build(BuildContext context) {
    return BlocProvider(
      create: (_) => HealthCubit(widget.healthRepository)..check(),
      child: MaterialApp.router(
        title: 'TalentaTalk',
        theme: ThemeData(colorSchemeSeed: Colors.indigo),
        darkTheme: ThemeData(colorSchemeSeed: Colors.indigo, brightness: Brightness.dark),
        routerConfig: _router,
      ),
    );
  }
}
