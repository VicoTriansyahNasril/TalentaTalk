import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../features/auth/data/auth_repository.dart';
import '../features/auth/presentation/auth_bloc.dart';
import '../features/system/data/health_repository.dart';
import '../features/system/presentation/health_cubit.dart';
import 'router.dart';

class TalentaTalkApp extends StatefulWidget {
  const TalentaTalkApp({super.key, required this.healthRepository, required this.authRepository});

  final HealthRepository healthRepository;
  final AuthRepository authRepository;

  @override
  State<TalentaTalkApp> createState() => _TalentaTalkAppState();
}

class _TalentaTalkAppState extends State<TalentaTalkApp> {
  late final AuthBloc _auth = AuthBloc(widget.authRepository)..add(const AuthStarted());
  late final GoRouter _router = createRouter(_auth);

  @override
  void dispose() {
    _router.dispose();
    _auth.close();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return MultiBlocProvider(
      providers: [
        BlocProvider.value(value: _auth),
        BlocProvider(create: (_) => HealthCubit(widget.healthRepository)..check()),
      ],
      child: MaterialApp.router(
        title: 'TalentaTalk',
        theme: ThemeData(colorSchemeSeed: Colors.indigo),
        darkTheme: ThemeData(colorSchemeSeed: Colors.indigo, brightness: Brightness.dark),
        routerConfig: _router,
      ),
    );
  }
}
