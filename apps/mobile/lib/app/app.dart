import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:go_router/go_router.dart';

import '../core/realtime/realtime_client.dart';
import '../features/auth/data/auth_repository.dart';
import '../features/auth/presentation/auth_bloc.dart';
import '../features/conversation/data/conversation_repository.dart';
import '../features/exams/data/exam_repository.dart';
import '../features/practice/data/audio_recorder.dart';
import '../features/profile/data/progress_repository.dart';
import '../features/practice/data/practice_repository.dart';
import '../features/practice/presentation/practice_item_page.dart';
import '../features/system/data/health_repository.dart';
import '../features/system/presentation/health_cubit.dart';
import 'router.dart';

class TalentaTalkApp extends StatefulWidget {
  const TalentaTalkApp({
    super.key,
    required this.healthRepository,
    required this.authRepository,
    required this.practiceRepository,
    required this.examRepository,
    required this.conversationRepository,
    required this.progressRepository,
    this.recorderFactory = RecordAudioRecorder.new,
    this.realtimeClient,
  });

  final HealthRepository healthRepository;
  final AuthRepository authRepository;
  final PracticeRepository practiceRepository;
  final ExamRepository examRepository;
  final ConversationRepository conversationRepository;
  final ProgressRepository progressRepository;
  final RecorderFactory recorderFactory;

  /// Live events while signed in (scoring results, conversation replies); optional in tests.
  final RealtimeClient? realtimeClient;

  @override
  State<TalentaTalkApp> createState() => _TalentaTalkAppState();
}

class _TalentaTalkAppState extends State<TalentaTalkApp> {
  late final AuthBloc _auth = AuthBloc(widget.authRepository)..add(const AuthStarted());
  late final GoRouter _router = createRouter(_auth);
  late final StreamSubscription<AuthState> _authSub;

  @override
  void initState() {
    super.initState();
    _authSub = _auth.stream.listen(_syncRealtime);
  }

  void _syncRealtime(AuthState state) {
    final realtime = widget.realtimeClient;
    if (realtime == null) return;
    if (state is Authenticated) {
      realtime.connect();
    } else {
      realtime.disconnect();
    }
  }

  @override
  void dispose() {
    _authSub.cancel();
    widget.realtimeClient?.disconnect();
    _router.dispose();
    _auth.close();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return MultiRepositoryProvider(
      providers: [
        RepositoryProvider.value(value: widget.practiceRepository),
        RepositoryProvider.value(value: widget.examRepository),
        RepositoryProvider.value(value: widget.conversationRepository),
        RepositoryProvider.value(value: widget.progressRepository),
        RepositoryProvider<RecorderFactory>.value(value: widget.recorderFactory),
        if (widget.realtimeClient != null) RepositoryProvider<RealtimeClient>.value(value: widget.realtimeClient!),
      ],
      child: MultiBlocProvider(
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
      ),
    );
  }
}
