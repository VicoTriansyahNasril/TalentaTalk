import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:talentatalk_mobile/features/exams/data/exam_repository.dart';
import 'package:talentatalk_mobile/features/exams/presentation/exam_history_page.dart';
import 'package:talentatalk_mobile/features/exams/presentation/exam_list_page.dart';
import 'package:talentatalk_mobile/features/exams/presentation/exam_result_page.dart';
import 'package:talentatalk_mobile/features/exams/presentation/exam_run_cubit.dart';
import 'package:talentatalk_mobile/features/exams/presentation/exam_run_page.dart';
import 'package:talentatalk_mobile/features/exams/presentation/onboarding_page.dart';
import 'package:talentatalk_mobile/features/practice/presentation/practice_item_page.dart' show RecorderFactory;

import '../../support/devices.dart';
import '../../support/fakes.dart';
import '../practice/support.dart' show attemptJson;
import 'support.dart';

/// Routes every exam test needs; `/` is a stand-in home with a button to [initial].
Map<String, Handler> examRoutes({String result = ''}) => {
  'GET /v1/catalog/exam-sets': (_) async => jsonBody(examSetsJson),
  'POST /v1/exam-sessions': (_) async => jsonBody(sessionJson(), 201),
  'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson()),
  'POST /v1/exam-sessions/x1/answers/1': (_) async => jsonBody(attemptJson(), 202),
  'POST /v1/exam-sessions/x1/answers/2': (_) async => jsonBody(attemptJson(), 202),
  'POST /v1/exam-sessions/x1/answers/3': (_) async => jsonBody(attemptJson(), 202),
  'POST /v1/exam-sessions/x1/finish': (_) async => jsonBody(sessionJson(status: 'scoring')),
  'GET /v1/exam-sessions/r1': (_) async => jsonBody(result.isEmpty ? completedJson() : result),
  'GET /v1/exam-sessions': (_) async => jsonBody(historyJson()),
  'POST /v1/placement/start': (_) async => jsonBody(sessionJson(purpose: 'placement'), 201),
  'POST /v1/placement/skip': (_) async => jsonBody(placementJson(status: 'skipped', level: 'beginner')),
};

Widget examApp(String initial, RouteAdapter adapter, {double scale = 1}) {
  final router = GoRouter(
    initialLocation: '/',
    routes: [
      GoRoute(
        path: '/',
        builder: (context, _) => Scaffold(
          body: Center(
            child: TextButton(onPressed: () => context.push(initial), child: const Text('buka')),
          ),
        ),
      ),
      GoRoute(path: '/onboarding', builder: (_, _) => const OnboardingPage()),
      GoRoute(path: '/exams', builder: (_, _) => const ExamListPage()),
      GoRoute(path: '/exams/history', builder: (_, _) => const ExamHistoryPage()),
      GoRoute(
        path: '/exams/session/:id',
        builder: (_, s) => ExamRunPage(sessionId: s.pathParameters['id']!),
      ),
      GoRoute(
        path: '/exams/result/:id',
        builder: (_, s) => ExamResultPage(sessionId: s.pathParameters['id']!),
      ),
    ],
  );
  addTearDown(router.dispose);
  return MultiRepositoryProvider(
    providers: [
      RepositoryProvider.value(value: ExamRepository(dioWith(adapter))),
      RepositoryProvider<RecorderFactory>.value(value: FakeRecorder.new),
    ],
    child: MaterialApp.router(builder: textScaleBuilder(scale), routerConfig: router),
  );
}

Future<RouteAdapter> openPage(
  WidgetTester tester,
  String location, {
  double scale = 1,
  String result = '',
  bool settle = true,
}) async {
  final adapter = RouteAdapter(examRoutes(result: result));
  await tester.pumpWidget(examApp(location, adapter, scale: scale));
  await tester.tap(find.text('buka'));
  if (settle) {
    await tester.pumpAndSettle();
  } else {
    // Polling pages never settle: let the route transition and first request finish.
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
  }
  return adapter;
}

/// Records the sentence on screen through the real (async) upload path.
Future<void> recordCurrent(WidgetTester tester) async {
  final cubit = tester.element(find.byType(ExamRunView)).read<ExamRunCubit>();
  await tester.runAsync(() async {
    await cubit.startRecording();
    await cubit.stopRecording();
  });
  await tester.pumpAndSettle();
}

void main() {
  group('onboarding', () {
    testWidgets('start opens the pre-test', (tester) async {
      final adapter = await openPage(tester, '/onboarding');
      expect(find.text('Mulai dengan pre-test'), findsOneWidget);
      await tester.tap(find.byKey(const Key('start-pretest')));
      await tester.pumpAndSettle();
      expect(adapter.count('POST /v1/placement/start'), 1);
      expect(find.byKey(const Key('exam-sentence')), findsOneWidget);
    });

    testWidgets('skip records the skip and goes back', (tester) async {
      final adapter = await openPage(tester, '/onboarding');
      await tester.tap(find.byKey(const Key('skip-pretest')));
      await tester.pumpAndSettle();
      expect(adapter.count('POST /v1/placement/skip'), 1);
      expect(find.text('buka'), findsOneWidget);
    });

    testWidgets('an unavailable pre-test shows the reason', (tester) async {
      final adapter = RouteAdapter({
        'POST /v1/placement/start': (_) async => jsonBody('{"status":404,"detail":"Pre-test belum tersedia"}', 404),
      });
      await tester.pumpWidget(examApp('/onboarding', adapter));
      await tester.tap(find.text('buka'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('start-pretest')));
      await tester.pumpAndSettle();
      expect(find.text('Pre-test belum tersedia'), findsOneWidget);
    });
  });

  testWidgets('exam list hides placement sets and starts a session', (tester) async {
    final adapter = await openPage(tester, '/exams');
    expect(find.text('Ujian Harian'), findsOneWidget);
    expect(find.text('Umum · 3 kalimat'), findsOneWidget);
    expect(find.text('Pre-test'), findsNothing);
    await tester.tap(find.text('Ujian Harian'));
    await tester.pumpAndSettle();
    expect(adapter.count('POST /v1/exam-sessions'), 1);
    expect(find.text('Kalimat 1 dari 3 · 0 terekam'), findsOneWidget);
  });

  testWidgets('run page records, advances and finishes into the result', (tester) async {
    final adapter = await openPage(tester, '/exams/session/x1');
    expect(find.text('I think so.'), findsOneWidget);
    await recordCurrent(tester);
    expect(adapter.count('POST /v1/exam-sessions/x1/answers/1'), 1);
    expect(find.text('Kalimat 2 dari 3 · 1 terekam'), findsOneWidget);
    expect(find.text(ExamRunCubit.saved), findsOneWidget);

    await tester.tap(find.byKey(const Key('position-3')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('exam-finish')), findsOneWidget);
    await tester.tap(find.byKey(const Key('exam-finish')));
    await tester.pumpAndSettle();
    expect(find.textContaining('Masih ada 2 kalimat'), findsOneWidget);
    await tester.tap(find.descendant(of: find.byType(AlertDialog), matching: find.text('Selesai')));
    await tester.pumpAndSettle();
    expect(adapter.count('POST /v1/exam-sessions/x1/finish'), 1);
    expect(find.text('Hasil'), findsOneWidget);
  });

  testWidgets('result page shows score, level, weak phonemes and every sentence', (tester) async {
    await openPage(
      tester,
      '/exams/result/r1',
      result: completedJson(purpose: 'placement', level: 'beginner'),
    );
    expect(find.byKey(const Key('exam-score')), findsOneWidget);
    expect(find.text('38'), findsOneWidget); // 37.5 rounded
    expect(find.text('Level awal Anda: Pemula'), findsOneWidget);
    expect(find.text('θ · 2/3 salah'), findsOneWidget);
    expect(find.text('1 dinilai · 1 dilewati · 1 gagal dinilai'), findsOneWidget);
    await tester.scrollUntilVisible(find.text('Gagal dinilai'), 200);
    expect(find.text('Dilewati'), findsOneWidget);
    expect(find.text('Gagal dinilai'), findsOneWidget);
  });

  testWidgets('result page waits while answers are scored', (tester) async {
    final scoring = sessionJson(
      status: 'scoring',
      answers: [
        answerJson(
          1,
          outcome: 'scored',
          attempt: attemptJson(status: 'done', scored: true),
        ),
        answerJson(2, outcome: 'pending', attempt: attemptJson()),
        answerJson(3),
      ],
    );
    await openPage(tester, '/exams/result/r1', result: scoring, settle: false);
    expect(find.byKey(const Key('result-waiting')), findsOneWidget);
    expect(find.text('1 dari 2 jawaban selesai dinilai.'), findsOneWidget);
    // Leave the page so the polling loop ends with the cubit.
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 3));
  });

  testWidgets('history lists pre-tests and exams', (tester) async {
    await openPage(tester, '/exams/history');
    expect(find.text('Pre-test'), findsOneWidget);
    expect(find.text('72 / 100'), findsOneWidget);
    expect(find.textContaining('Level Menengah'), findsOneWidget);
    expect(find.text('Berjalan · 1/3'), findsOneWidget);
    await tester.tap(find.text('Ujian Harian'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('exam-sentence')), findsOneWidget);
  });

  group('responsive and safe area', () {
    forEachDeviceAndScale('onboarding', (tester, device, scale) async {
      await useDevice(tester, device);
      await openPage(tester, '/onboarding', scale: scale);
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.byKey(const Key('start-pretest')), device);
      expectWithinSafeArea(tester, find.byKey(const Key('skip-pretest')), device);
    });

    forEachDeviceAndScale('exam run (idle, recording, last sentence)', (tester, device, scale) async {
      await useDevice(tester, device);
      await openPage(tester, '/exams/session/x1', scale: scale);
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.byKey(const Key('exam-record')), device);
      expectWithinSafeArea(tester, find.byKey(const Key('exam-next')), device);

      final cubit = tester.element(find.byType(ExamRunView)).read<ExamRunCubit>();
      await cubit.startRecording();
      await tester.pump();
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.byKey(const Key('exam-record')), device);
      await tester.runAsync(cubit.stopRecording);
      await tester.pumpAndSettle();

      cubit.goTo(2);
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.byKey(const Key('exam-finish')), device);
    });

    forEachDeviceAndScale('exam result', (tester, device, scale) async {
      await useDevice(tester, device);
      await openPage(
        tester,
        '/exams/result/r1',
        scale: scale,
        result: completedJson(purpose: 'placement', level: 'beginner'),
      );
      expect(tester.takeException(), isNull);
      await tester.scrollUntilVisible(find.byKey(const Key('answer-3')), 200);
      expect(tester.takeException(), isNull);
    });

    forEachDeviceAndScale('exam list and history', (tester, device, scale) async {
      await useDevice(tester, device);
      await openPage(tester, '/exams', scale: scale);
      expect(tester.takeException(), isNull);
      await tester.tap(find.byTooltip('Riwayat'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.text('Pre-test'), device);
    });

    testWidgets('tablet shows sentence and progress side by side, phone stacks them', (tester) async {
      await useDevice(tester, tabletLandscape);
      await openPage(tester, '/exams/session/x1');
      final sentence = tester.getRect(find.byKey(const Key('exam-sentence')));
      final progress = tester.getRect(find.byKey(const Key('exam-progress')));
      expect(progress.left, greaterThan(sentence.right));

      await useDevice(tester, smallPhone);
      await tester.pumpAndSettle();
      final sentence2 = tester.getRect(find.byKey(const Key('exam-sentence')));
      final progress2 = tester.getRect(find.byKey(const Key('exam-progress')));
      expect(sentence2.top, greaterThan(progress2.bottom));
    });

    testWidgets('result shows summary and sentences side by side on tablets', (tester) async {
      await useDevice(tester, tabletPortrait);
      await openPage(tester, '/exams/result/r1');
      final score = tester.getRect(find.byKey(const Key('exam-score')));
      final first = tester.getRect(find.byKey(const Key('answer-1')));
      expect(first.left, greaterThan(score.right));
      final wide = tester.getRect(find.byKey(const Key('answer-1')));
      expect(wide.right, lessThanOrEqualTo(768));
    });

    testWidgets('content width is capped on very wide screens', (tester) async {
      await useDevice(tester, (const Size(1366, 1024), EdgeInsets.zero));
      await openPage(tester, '/exams/result/r1');
      final score = tester.getRect(find.byKey(const Key('exam-score')));
      final item = tester.getRect(find.byKey(const Key('answer-1')));
      expect(item.right - score.left, lessThanOrEqualTo(960));
    });
  });
}
