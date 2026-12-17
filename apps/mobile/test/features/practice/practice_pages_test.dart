import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/features/practice/data/models.dart';
import 'package:talentatalk_mobile/features/practice/data/practice_repository.dart';
import 'package:talentatalk_mobile/features/practice/presentation/attempt_cubit.dart';
import 'package:talentatalk_mobile/features/practice/presentation/category_items_page.dart';
import 'package:talentatalk_mobile/features/practice/presentation/practice_home_page.dart';
import 'package:talentatalk_mobile/features/practice/presentation/practice_item_page.dart';

import '../../support/fakes.dart';
import 'support.dart';

const item = PracticeItem(
  id: 'i1',
  kind: PronunciationKind.word,
  category: 'θ',
  text: 'think',
  ipa: '/θɪŋk/',
  meaning: 'berpikir',
);

/// Device presets: logical size and safe-area padding (notch/Dynamic Island + home indicator).
const smallPhone = (Size(320, 568), EdgeInsets.zero);
const notchedPhone = (Size(390, 844), EdgeInsets.only(top: 59, bottom: 34));
const tabletPortrait = (Size(768, 1024), EdgeInsets.only(top: 24, bottom: 20));
const tabletLandscape = (Size(1024, 768), EdgeInsets.only(left: 44, right: 44, bottom: 21));

Future<void> useDevice(WidgetTester tester, (Size, EdgeInsets) device) async {
  final (size, padding) = device;
  tester.view
    ..devicePixelRatio = 1
    ..physicalSize = size
    ..padding = FakeViewPadding(left: padding.left, top: padding.top, right: padding.right, bottom: padding.bottom)
    ..viewPadding = FakeViewPadding(left: padding.left, top: padding.top, right: padding.right, bottom: padding.bottom);
  addTearDown(tester.view.reset);
}

Widget harness(Widget child, {double textScale = 1, PracticeRepository? repository}) => MultiRepositoryProvider(
  providers: [
    RepositoryProvider.value(value: repository ?? PracticeRepository(dioWith(RouteAdapter({})))),
    RepositoryProvider<RecorderFactory>.value(value: FakeRecorder.new),
  ],
  child: MaterialApp(
    builder: (context, child) => MediaQuery(
      data: MediaQuery.of(context).copyWith(textScaler: TextScaler.linear(textScale)),
      child: child!,
    ),
    home: child,
  ),
);

AttemptCubit scoredCubit() => AttemptCubit(
  repository: PracticeRepository(
    dioWith(
      RouteAdapter({
        'POST /v1/pronunciation/attempts': (_) async => jsonBody(attemptJson(), 202),
        'GET /v1/pronunciation/attempts/a1': (_) async => jsonBody(attemptJson(status: 'done', scored: true)),
      }),
    ),
  ),
  recorder: FakeRecorder(),
  itemId: 'i1',
  pollInterval: Duration.zero,
);

/// Pumps the practice view and drives it to the scored result (real async for file I/O).
Future<AttemptCubit> pumpScored(WidgetTester tester, {double textScale = 1}) async {
  final cubit = scoredCubit();
  addTearDown(cubit.close);
  await tester.pumpWidget(
    harness(
      BlocProvider.value(
        value: cubit,
        child: const PracticeItemView(item: item),
      ),
      textScale: textScale,
    ),
  );
  await tester.runAsync(() async {
    await cubit.startRecording();
    await cubit.stopRecording();
  });
  await tester.pumpAndSettle();
  expect(cubit.state, isA<AttemptScored>());
  return cubit;
}

void expectRecordButtonAboveSystemUi(WidgetTester tester, (Size, EdgeInsets) device) {
  final (size, padding) = device;
  final rect = tester.getRect(find.byKey(const Key('record-button')));
  expect(rect.bottom, lessThanOrEqualTo(size.height - padding.bottom), reason: 'under the home indicator');
  expect(rect.left, greaterThanOrEqualTo(padding.left));
  expect(rect.right, lessThanOrEqualTo(size.width - padding.right));
}

void main() {
  testWidgets('home lists categories per kind', (tester) async {
    final adapter = RouteAdapter({
      'GET /v1/catalog/pronunciation/categories': (o) async =>
          jsonBody(o.queryParameters['kind'] == 'word' ? categoriesJson : '[]'),
    });
    await tester.pumpWidget(harness(const PracticeHomePage(), repository: PracticeRepository(dioWith(adapter))));
    await tester.pumpAndSettle();
    expect(find.text('Belum ada materi untuk jenis ini.'), findsOneWidget); // Fonem tab first

    await tester.tap(find.text('Kata'));
    await tester.pumpAndSettle();
    expect(find.text('θ'), findsOneWidget);
    expect(find.text('2 materi'), findsOneWidget);
    expect(adapter.calls.map((c) => c.queryParameters['kind']), containsAll(['phoneme', 'word']));
  });

  testWidgets('category page lists items with IPA and meaning', (tester) async {
    final adapter = RouteAdapter({
      'GET /v1/catalog/pronunciation': (_) async => jsonBody('{"items":[$itemJson],"next_cursor":null}'),
    });
    await tester.pumpWidget(
      harness(
        const CategoryItemsPage(kind: PronunciationKind.word, category: 'θ'),
        repository: PracticeRepository(dioWith(adapter)),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.text('think'), findsOneWidget);
    expect(find.text('/θɪŋk/ · berpikir'), findsOneWidget);
    expect(find.text('Muat lagi'), findsNothing);
  });

  testWidgets('practice page shows score and phoneme chips', (tester) async {
    await useDevice(tester, notchedPhone);
    await pumpScored(tester);
    expect(find.byKey(const Key('attempt-score')), findsOneWidget);
    expect(find.text('75'), findsOneWidget);
    expect(find.text('→ s'), findsOneWidget); // substituted θ
    expect(find.text('+ə'), findsOneWidget); // extra
    expect(find.text('Coba lagi'), findsOneWidget);
    expect(find.textContaining('Mode uji'), findsOneWidget);
  });

  testWidgets('record button starts and stops recording', (tester) async {
    await useDevice(tester, smallPhone);
    await tester.pumpWidget(harness(const PracticeItemPage(item: item)));
    expect(find.text('Rekam'), findsOneWidget);
    await tester.tap(find.byKey(const Key('record-button')));
    await tester.pump();
    expect(find.textContaining('Berhenti'), findsOneWidget);
    expect(find.text('Merekam… ucapkan sekarang'), findsOneWidget);
  });

  group('responsive and safe area', () {
    for (final (name, device) in [
      ('small phone', smallPhone),
      ('notched phone', notchedPhone),
      ('tablet portrait', tabletPortrait),
      ('tablet landscape', tabletLandscape),
    ]) {
      for (final scale in [1.0, 1.3, 2.0]) {
        testWidgets('$name at text scale $scale: no overflow, button clear of system UI', (tester) async {
          await useDevice(tester, device);
          await pumpScored(tester, textScale: scale);
          expect(tester.takeException(), isNull);
          expect(find.byKey(const Key('item-text')), findsOneWidget);
          expectRecordButtonAboveSystemUi(tester, device);

          // Recording state too (longest button label).
          final cubit = tester.element(find.byType(PracticeItemView)).read<AttemptCubit>();
          cubit.reset();
          await cubit.startRecording();
          await tester.pump();
          expect(tester.takeException(), isNull);
          expectRecordButtonAboveSystemUi(tester, device);
          // Finish the flow so no recording timer outlives the test.
          await tester.runAsync(cubit.stopRecording);
          await tester.pumpAndSettle();
        });
      }
    }

    testWidgets('tablet shows item and result side by side, phone stacks them', (tester) async {
      await useDevice(tester, tabletLandscape);
      await pumpScored(tester);
      final itemRect = tester.getRect(find.byKey(const Key('item-text')));
      final scoreRect = tester.getRect(find.byKey(const Key('attempt-score')));
      expect(scoreRect.left, greaterThan(itemRect.right));

      await useDevice(tester, smallPhone);
      await tester.pumpAndSettle();
      final itemRect2 = tester.getRect(find.byKey(const Key('item-text')));
      final scoreRect2 = tester.getRect(find.byKey(const Key('attempt-score')));
      expect(scoreRect2.top, greaterThan(itemRect2.bottom));
    });

    testWidgets('content width is capped on wide screens', (tester) async {
      await useDevice(tester, (const Size(1366, 1024), EdgeInsets.zero));
      await pumpScored(tester);
      final card = tester.getRect(find.byType(Card).first);
      final score = tester.getRect(find.byType(Card).last);
      expect(score.right - card.left, lessThanOrEqualTo(960));
    });

    testWidgets('home and category lists fit a small phone at large text', (tester) async {
      await useDevice(tester, smallPhone);
      final adapter = RouteAdapter({
        'GET /v1/catalog/pronunciation/categories': (_) async => jsonBody(categoriesJson),
        'GET /v1/catalog/pronunciation': (_) async => jsonBody('{"items":[$itemJson],"next_cursor":"i1"}'),
      });
      final repo = PracticeRepository(dioWith(adapter));
      await tester.pumpWidget(harness(const PracticeHomePage(), repository: repo, textScale: 2));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      await tester.pumpWidget(
        harness(
          const CategoryItemsPage(kind: PronunciationKind.word, category: 'θ'),
          repository: repo,
          textScale: 2,
        ),
      );
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
    });
  });
}
