import 'package:bloc_test/bloc_test.dart';
import 'package:mocktail/mocktail.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:talentatalk_mobile/features/auth/data/models.dart';
import 'package:talentatalk_mobile/features/auth/presentation/auth_bloc.dart';
import 'package:talentatalk_mobile/features/exams/data/models.dart' show Level;
import 'package:talentatalk_mobile/features/profile/data/models.dart';
import 'package:talentatalk_mobile/features/profile/data/progress_repository.dart';
import 'package:talentatalk_mobile/features/profile/presentation/activity_bars.dart';
import 'package:talentatalk_mobile/features/profile/presentation/history_page.dart';
import 'package:talentatalk_mobile/features/profile/presentation/profile_page.dart';

import '../../support/devices.dart';
import '../../support/fakes.dart';

class _MockAuth extends MockBloc<AuthEvent, AuthState> implements AuthBloc {}

const user = AuthUser(id: 'u1', name: 'Sari', email: 'sari@example.com', role: 'talent', organizationName: 'PT Contoh');

String daily() {
  final days = [
    for (var i = 0; i < 14; i++)
      '{"date":"2026-12-${(4 + i).toString().padLeft(2, '0')}","count":${i == 13
          ? 3
          : i == 12
          ? 1
          : 0}}',
  ];
  return '[${days.join(',')}]';
}

String progressJson({String placement = '{"status":"completed","level":"intermediate","score":62.0}'}) =>
    '{"placement":$placement,'
    '"practice":{"scored":8,"average_score":74.3,"best_score":95.0},'
    '"exams":{"completed":2,"average_score":80.0,"best_score":90.0,"latest_score":90.0},'
    '"conversations":{"conversations":1,"interviews":2,"average_wpm":118.6},'
    '"activity":{"active_days_30":5,"streak_days":2,"last_active_at":"2026-12-17T08:00:00Z","daily":${daily()}}}';

String item(
  String id,
  String kind,
  String title, {
  String status = 'completed',
  String score = 'null',
  String wpm = 'null',
}) =>
    '{"id":"$id","kind":"$kind","title":"$title","status":"$status","score":$score,"wpm":$wpm,'
    '"level":null,"at":"2026-12-17T08:00:00Z"}';

String page(List<String> items, [String? next]) =>
    '{"items":[${items.join(',')}],"next_cursor":${next == null ? 'null' : '"$next"'}}';

RouteAdapter adapter() => RouteAdapter({
  'GET /v1/me/progress': (_) async => jsonBody(progressJson()),
  'GET /v1/me/history': (o) async {
    final kind = o.queryParameters['kind'];
    if (kind == 'interview') return jsonBody(page([item('i1', 'interview', 'Simulasi wawancara', wpm: '120.0')]));
    if (o.queryParameters['cursor'] != null) {
      return jsonBody(page([item('p1', 'practice', 'think', status: 'done', score: '70.0')]));
    }
    return jsonBody(
      page([
        item('e1', 'exam', 'Ujian 1', score: '88.0'),
        item('c1', 'conversation', 'Remote work', status: 'active'),
      ], 'c1'),
    );
  },
});

Widget app(RouteAdapter adapter, {String initial = '/profile', double scale = 1, AuthBloc? auth}) {
  final bloc = auth ?? _MockAuth();
  if (auth == null) whenListen(bloc, const Stream<AuthState>.empty(), initialState: const Authenticated(user));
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
      GoRoute(path: '/profile', builder: (_, _) => const ProfilePage()),
      GoRoute(path: '/history', builder: (_, _) => const HistoryPage()),
      for (final path in ['/exams/result/:id', '/exams/session/:id', '/conversation/:id', '/conversation/:id/summary'])
        GoRoute(
          path: path,
          builder: (_, s) => Scaffold(appBar: AppBar(), body: Text('halaman ${s.uri.path}')),
        ),
    ],
  );
  addTearDown(router.dispose);
  return RepositoryProvider.value(
    value: ProgressRepository(dioWith(adapter)),
    child: BlocProvider<AuthBloc>.value(
      value: bloc,
      child: MaterialApp.router(builder: textScaleBuilder(scale), routerConfig: router),
    ),
  );
}

Future<void> open(WidgetTester tester, Widget widget) async {
  await tester.pumpWidget(widget);
  await tester.tap(find.text('buka'));
  await tester.pumpAndSettle();
}

void main() {
  group('repository', () {
    test('parses progress and history', () async {
      final a = adapter();
      final repo = ProgressRepository(dioWith(a));
      final s = await repo.progress();
      expect(s.placementLevel, Level.intermediate);
      expect(s.practiceAverage, 74.3);
      expect(s.daily, hasLength(14));
      expect(s.daily.last.count, 3);
      expect(s.streakDays, 2);
      final p = await repo.history(kind: HistoryKind.interview);
      expect(p.items.single.kind, HistoryKind.interview);
      expect(p.items.single.wpm, 120);
      expect(a.calls.last.queryParameters['kind'], 'interview');
      final first = await repo.history();
      expect(first.nextCursor, 'c1');
      expect(first.items.first.location, '/exams/result/e1');
      expect(first.items.last.location, '/conversation/c1');
    });
  });

  testWidgets('profile shows statistics, activity and account', (tester) async {
    await open(tester, app(adapter()));
    expect(find.text('Sari'), findsOneWidget);
    expect(find.text('Menengah'), findsOneWidget);
    expect(find.text('74.3'), findsOneWidget);
    expect(find.text('119 kata/menit'), findsOneWidget);
    expect(find.text('5 hari aktif dalam 30 hari · beruntun 2 hari'), findsOneWidget);
    expect(find.byKey(const Key('activity-2026-12-17')), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('profile-history')));
    await tester.tap(find.byKey(const Key('profile-history')));
    await tester.pumpAndSettle();
    expect(find.text('Riwayat'), findsOneWidget);
  });

  testWidgets('profile without a pre-test and logout', (tester) async {
    final a = RouteAdapter({
      'GET /v1/me/progress': (_) async =>
          jsonBody(progressJson(placement: '{"status":"none","level":null,"score":null}')),
    });
    final auth = _MockAuth();
    whenListen(auth, const Stream<AuthState>.empty(), initialState: const Authenticated(user));
    await open(tester, app(a, auth: auth));
    expect(find.text('Belum ada'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('profile-logout')));
    await tester.tap(find.byKey(const Key('profile-logout')));
    verify(() => auth.add(const LogoutRequested())).called(1);
  });

  testWidgets('profile load error can be retried', (tester) async {
    var calls = 0;
    final a = RouteAdapter({
      'GET /v1/me/progress': (_) async => ++calls == 1 ? jsonBody('{}', 500) : jsonBody(progressJson()),
    });
    await open(tester, app(a));
    expect(find.textContaining('Tidak dapat terhubung'), findsOneWidget);
    await tester.tap(find.text('Coba lagi'));
    await tester.pumpAndSettle();
    expect(find.text('74.3'), findsOneWidget);
  });

  testWidgets('history pages, filters and opens details', (tester) async {
    final a = adapter();
    await open(tester, app(a, initial: '/history'));
    expect(find.text('Ujian 1'), findsOneWidget);
    expect(find.text('88 / 100'), findsOneWidget);
    await tester.tap(find.byKey(const Key('history-more')));
    await tester.pumpAndSettle();
    expect(find.text('think'), findsOneWidget);

    await tester.tap(find.text('Ujian 1'));
    await tester.pumpAndSettle();
    expect(find.text('halaman /exams/result/e1'), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remote work'));
    await tester.pumpAndSettle();
    expect(find.text('halaman /conversation/c1'), findsOneWidget);
    await tester.pageBack();
    await tester.pumpAndSettle();

    await tester.ensureVisible(find.byKey(const Key('filter-interview')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('filter-interview')));
    await tester.pumpAndSettle();
    expect(find.text('Simulasi wawancara'), findsOneWidget);
    expect(find.text('Ujian 1'), findsNothing);
    expect(find.text('120 kpm'), findsOneWidget);
    expect(a.calls.last.queryParameters['kind'], 'interview');
  });

  testWidgets('empty history', (tester) async {
    final a = RouteAdapter({'GET /v1/me/history': (_) async => jsonBody(page([]))});
    await open(tester, app(a, initial: '/history'));
    expect(find.text('Belum ada riwayat.'), findsOneWidget);
  });

  group('responsive and safe area', () {
    forEachDeviceAndScale('profile', (tester, device, scale) async {
      await useDevice(tester, device);
      await open(tester, app(adapter(), scale: scale));
      expect(tester.takeException(), isNull);
      // Cards can be taller than a landscape phone at 2× text; check their parts.
      for (final finder in [
        find.text('Level awal'),
        find.text('Aktivitas 14 hari terakhir'),
        find.byType(ActivityBars),
        find.byKey(const Key('profile-logout')),
      ]) {
        await tester.ensureVisible(finder);
        await tester.pumpAndSettle();
        expectWithinSafeArea(tester, finder, device);
      }
    });

    forEachDeviceAndScale('history', (tester, device, scale) async {
      await useDevice(tester, device);
      await open(tester, app(adapter(), initial: '/history', scale: scale));
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.byKey(const Key('filter-all')), device);
      await tester.scrollUntilVisible(
        find.byKey(const Key('history-more')),
        100,
        scrollable: find.descendant(of: find.byKey(const Key('history-list')), matching: find.byType(Scrollable)).first,
      );
      await tester.pumpAndSettle();
      expectWithinSafeArea(tester, find.byKey(const Key('history-more')), device);
    });

    testWidgets('stat cards use two columns from 700 px', (tester) async {
      await useDevice(tester, tabletPortrait);
      await open(tester, app(adapter()));
      final level = tester.getRect(find.byKey(const Key('stat-level')));
      final practice = tester.getRect(find.byKey(const Key('stat-practice')));
      expect(practice.left, greaterThan(level.right));
    });
  });
}
