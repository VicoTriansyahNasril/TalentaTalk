import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:talentatalk_mobile/features/auth/data/models.dart';
import 'package:talentatalk_mobile/features/auth/presentation/auth_bloc.dart';
import 'package:talentatalk_mobile/features/exams/data/exam_repository.dart';
import 'package:talentatalk_mobile/features/home/presentation/home_page.dart';
import 'package:talentatalk_mobile/features/system/presentation/health_cubit.dart';

import '../../support/devices.dart';
import '../../support/fakes.dart';
import '../exams/support.dart';

class _MockAuth extends MockBloc<AuthEvent, AuthState> implements AuthBloc {}

class _MockHealth extends MockCubit<HealthState> implements HealthCubit {}

const user = AuthUser(id: 'u1', name: 'Sari', email: 'sari@example.com', role: 'talent', organizationName: 'PT Contoh');

Widget homeApp(String placement, {double scale = 1}) {
  final auth = _MockAuth();
  whenListen(auth, const Stream<AuthState>.empty(), initialState: const Authenticated(user));
  final health = _MockHealth();
  whenListen(health, const Stream<HealthState>.empty(), initialState: const HealthOnline('0.1.0'));
  final router = GoRouter(
    routes: [
      GoRoute(path: '/', builder: (_, _) => const HomePage()),
      for (final path in ['/onboarding', '/exams', '/exams/history', '/practice', '/exams/session/:id', '/profile'])
        GoRoute(
          path: path,
          builder: (_, s) => Scaffold(appBar: AppBar(), body: Text('halaman ${s.uri.path}')),
        ),
    ],
  );
  addTearDown(router.dispose);
  return RepositoryProvider.value(
    value: ExamRepository(
      dioWith(
        RouteAdapter({
          'GET /v1/placement': (_) async => jsonBody(placement),
          'POST /v1/placement/start': (_) async => jsonBody(sessionJson(purpose: 'placement'), 201),
        }),
      ),
    ),
    child: MultiBlocProvider(
      providers: [
        BlocProvider<AuthBloc>.value(value: auth),
        BlocProvider<HealthCubit>.value(value: health),
      ],
      child: MaterialApp.router(builder: textScaleBuilder(scale), routerConfig: router),
    ),
  );
}

void main() {
  testWidgets('without a pre-test, onboarding opens once by itself', (tester) async {
    await tester.pumpWidget(homeApp(placementJson()));
    await tester.pumpAndSettle();
    expect(find.text('halaman /onboarding'), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();
    expect(find.text('Halo, Sari'), findsOneWidget, reason: 'back on home');
    expect(find.text('halaman /onboarding'), findsNothing, reason: 'not reopened after reload');
    expect(find.byKey(const Key('placement-start')), findsOneWidget);
  });

  testWidgets('pending pre-test offers to continue', (tester) async {
    await tester.pumpWidget(homeApp(placementJson(pending: 'x9')));
    await tester.pumpAndSettle();
    expect(find.text('Pre-test belum selesai'), findsOneWidget);
    await tester.tap(find.byKey(const Key('placement-continue')));
    await tester.pumpAndSettle();
    expect(find.text('halaman /exams/session/x9'), findsOneWidget);
  });

  testWidgets('unavailable pre-test does not open onboarding', (tester) async {
    await tester.pumpWidget(homeApp(placementJson(available: false)));
    await tester.pumpAndSettle();
    expect(find.text('Pre-test belum tersedia di organisasi Anda.'), findsOneWidget);
    expect(find.byKey(const Key('placement-start')), findsNothing);
  });

  testWidgets('completed pre-test shows the level and allows a retake', (tester) async {
    await tester.pumpWidget(homeApp(placementJson(status: 'completed', level: 'advanced', score: 81)));
    await tester.pumpAndSettle();
    expect(find.text('Level awal: Mahir'), findsOneWidget);
    expect(find.text('Skor pre-test 81 / 100.'), findsOneWidget);
    await tester.tap(find.byKey(const Key('placement-retake')));
    await tester.pumpAndSettle();
    expect(find.text('halaman /exams/session/x1'), findsOneWidget);
  });

  testWidgets('action cards open exams and history', (tester) async {
    await tester.pumpWidget(homeApp(placementJson(status: 'skipped', level: 'beginner')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('home-exams')));
    await tester.pumpAndSettle();
    expect(find.text('halaman /exams'), findsOneWidget);
  });

  testWidgets('the profile button and card open the profile', (tester) async {
    await tester.pumpWidget(homeApp(placementJson(status: 'skipped', level: 'beginner')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('home-profile')));
    await tester.pumpAndSettle();
    expect(find.text('halaman /profile'), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.byKey(const Key('home-activity')));
    await tester.tap(find.byKey(const Key('home-activity')));
    await tester.pumpAndSettle();
    expect(find.text('halaman /profile'), findsOneWidget);
  });

  group('responsive and safe area', () {
    forEachDeviceAndScale('home with every placement state', (tester, device, scale) async {
      await useDevice(tester, device);
      for (final json in [
        placementJson(pending: 'x9'),
        placementJson(status: 'completed', level: 'intermediate', score: 72),
        placementJson(available: false),
      ]) {
        await tester.pumpWidget(const SizedBox()); // fresh scroll position per state
        await tester.pumpWidget(homeApp(json, scale: scale));
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        expectWithinSafeArea(tester, find.byKey(const Key('home-profile')), device);
        final title = find.byKey(const Key('placement-title'));
        await tester.ensureVisible(title);
        await tester.pumpAndSettle();
        expectWithinSafeArea(tester, title, device);
        final history = find.byKey(const Key('home-history'));
        await tester.ensureVisible(history);
        await tester.pumpAndSettle();
        expectWithinSafeArea(tester, history, device);
      }
    });

    testWidgets('action cards use two columns from 700 px', (tester) async {
      await useDevice(tester, tabletPortrait);
      await tester.pumpWidget(homeApp(placementJson(status: 'skipped', level: 'beginner')));
      await tester.pumpAndSettle();
      final practice = tester.getRect(find.byKey(const Key('home-practice')));
      final exams = tester.getRect(find.byKey(const Key('home-exams')));
      expect(exams.left, greaterThan(practice.right));
      expect(exams.top, practice.top);

      await useDevice(tester, notchedPhone);
      await tester.pumpAndSettle();
      final practice2 = tester.getRect(find.byKey(const Key('home-practice')));
      final exams2 = tester.getRect(find.byKey(const Key('home-exams')));
      expect(exams2.top, greaterThan(practice2.bottom));
    });
  });
}
