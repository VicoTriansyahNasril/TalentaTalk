import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:go_router/go_router.dart';
import 'package:talentatalk_mobile/core/realtime/events.dart';
import 'package:talentatalk_mobile/core/realtime/realtime_client.dart';
import 'package:talentatalk_mobile/features/conversation/data/conversation_repository.dart';
import 'package:talentatalk_mobile/features/conversation/presentation/conversation_home_page.dart';
import 'package:talentatalk_mobile/features/conversation/presentation/conversation_page.dart';
import 'package:talentatalk_mobile/features/conversation/presentation/conversation_summary_page.dart';
import 'package:talentatalk_mobile/features/exams/data/exam_repository.dart';
import 'package:talentatalk_mobile/features/practice/presentation/practice_item_page.dart' show RecorderFactory;

import '../../support/devices.dart';
import '../../support/fakes.dart';
import '../../support/realtime.dart';
import '../exams/support.dart' show placementJson;
import 'support.dart';

Map<String, dynamic> j(String json) => jsonDecode(json) as Map<String, dynamic>;

class Harness {
  Harness({String session = '', String summary = ''})
    : adapter = RouteAdapter({
        'GET /v1/placement': (_) async => jsonBody(placementJson(status: 'completed', level: 'beginner', score: 40)),
        'GET /v1/catalog/conversation-topics': (_) async => jsonBody(topicsJson),
        'POST /v1/conversations': (_) async => jsonBody(conversationJson(), 201),
        'GET /v1/conversations/c1': (_) async => jsonBody(session.isEmpty ? conversationJson() : session),
        'POST /v1/conversations/c1/turns': (_) async => jsonBody(userTurnJson(status: 'queued'), 202),
        'POST /v1/conversations/c1/end': (_) async => jsonBody(conversationJson(status: 'summarizing')),
        'GET /v1/conversations/s1': (_) async =>
            jsonBody(summary.isEmpty ? conversationJson(id: 's1', status: 'completed', report: reportJson) : summary),
      });

  final RouteAdapter adapter;
  final realtime = FakeRealtimeClient();

  Widget app(String initial, {double scale = 1}) {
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
        GoRoute(path: '/conversation', builder: (_, _) => const ConversationHomePage()),
        GoRoute(
          path: '/conversation/:id',
          builder: (_, s) => ConversationPage(sessionId: s.pathParameters['id']!),
        ),
        GoRoute(
          path: '/conversation/:id/summary',
          builder: (_, s) => ConversationSummaryPage(sessionId: s.pathParameters['id']!),
        ),
      ],
    );
    addTearDown(router.dispose);
    addTearDown(realtime.dispose);
    return MultiRepositoryProvider(
      providers: [
        RepositoryProvider.value(value: ConversationRepository(dioWith(adapter))),
        RepositoryProvider.value(value: ExamRepository(dioWith(adapter))),
        RepositoryProvider<RecorderFactory>.value(value: FakeRecorder.new),
        RepositoryProvider<RealtimeClient>.value(value: realtime),
      ],
      child: MaterialApp.router(builder: textScaleBuilder(scale), routerConfig: router),
    );
  }

  Future<void> open(WidgetTester tester, String location, {double scale = 1}) async {
    await tester.pumpWidget(app(location, scale: scale));
    await tester.tap(find.text('buka'));
    await tester.pumpAndSettle();
  }
}

void main() {
  testWidgets('topics are filtered by the placement level; starting opens the chat', (tester) async {
    final h = Harness();
    await h.open(tester, '/conversation');
    expect(find.text('Remote work'), findsOneWidget);
    final topicCall = h.adapter.calls.lastWhere((c) => c.path == '/v1/catalog/conversation-topics');
    expect(topicCall.queryParameters['level'], 'beginner');

    await tester.tap(find.byKey(const Key('level-all')));
    await tester.pumpAndSettle();
    expect(h.adapter.calls.last.queryParameters.containsKey('level'), isFalse);

    await tester.tap(find.text('Remote work'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('conversation-input')), findsOneWidget);
    expect(find.textContaining("Let's practise"), findsOneWidget);
  });

  testWidgets('sending a turn streams the reply and shows grammar feedback', (tester) async {
    final h = Harness();
    await h.open(tester, '/conversation/c1');
    await tester.enterText(find.byKey(const Key('conversation-input')), 'i like it.');
    await tester.tap(find.byKey(const Key('conversation-send')));
    // The spinner never settles; pump a few frames instead.
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.text('Menyiapkan balasan…'), findsOneWidget);
    expect(find.text('i like it.'), findsOneWidget);

    h.realtime.emit(const ConversationDelta(sessionId: 'c1', replyTo: 't2', delta: 'Thanks for '));
    await tester.pump();
    expect(find.text('Thanks for '), findsOneWidget);

    h.realtime.emit(
      ConversationReplied(sessionId: 'c1', userTurn: j(userTurnJson()), assistantTurn: j(replyTurnJson())),
    );
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('streaming-reply')), findsNothing);
    expect(find.textContaining('What do you find most interesting'), findsOneWidget);
    expect(find.text('Perbaikan (1)'), findsWidgets);
    expect(find.text('Mode uji'), findsOneWidget);
  });

  testWidgets('ending asks first, then opens the summary', (tester) async {
    final h = Harness();
    await h.open(tester, '/conversation/c1');
    await tester.tap(find.byKey(const Key('conversation-end')));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, 'Akhiri'));
    // The summary page keeps a spinner while the summary is generated.
    for (var i = 0; i < 5; i++) {
      await tester.pump(const Duration(milliseconds: 300));
    }
    expect(h.adapter.count('POST /v1/conversations/c1/end'), 1);
    expect(find.text('Ringkasan sesi'), findsOneWidget);
    expect(find.byKey(const Key('summary-waiting')), findsOneWidget);
  });

  testWidgets('summary shows WPM, feedback and grammar notes', (tester) async {
    final h = Harness();
    await h.open(tester, '/conversation/s1/summary');
    expect(find.text('118 kata/menit'), findsOneWidget);
    expect(find.text('Sesi latihan selesai.'), findsOneWidget);
    expect(find.text('Menyelesaikan 2 giliran bicara'), findsOneWidget);
    expect(find.textContaining('"i" → "I"'), findsOneWidget);
    expect(find.text('Mode uji'), findsOneWidget);
  });

  testWidgets('summary without AI feedback says so', (tester) async {
    final report = reportJson.replaceFirst(RegExp(r'"feedback":\{.*\}\}$'), '"feedback":null}');
    final h = Harness(
      summary: conversationJson(id: 's1', status: 'completed', report: report),
    );
    await h.open(tester, '/conversation/s1/summary');
    expect(find.byKey(const Key('summary-no-feedback')), findsOneWidget);
  });

  group('responsive and safe area', () {
    forEachDeviceAndScale('conversation home', (tester, device, scale) async {
      await useDevice(tester, device);
      await Harness().open(tester, '/conversation', scale: scale);
      await tester.ensureVisible(find.byKey(const Key('start-interview')));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.byKey(const Key('start-interview')), device);
    });

    forEachDeviceAndScale('chat with the keyboard open', (tester, device, scale) async {
      final keyboard = device.$1.height > 600 ? 300.0 : 200.0;
      await useDevice(tester, device, keyboard: keyboard);
      final session = conversationJson(
        kind: 'interview',
        questions: '["Tell me about yourself.","Why us?"]',
        turns: [turnJson(), userTurnJson(wpm: 120), replyTurnJson()],
      );
      await Harness(session: session).open(tester, '/conversation/c1', scale: scale);
      expect(tester.takeException(), isNull);
      for (final key in ['conversation-input', 'conversation-send', 'conversation-record']) {
        expectWithinSafeArea(tester, find.byKey(Key(key)), device, keyboard: keyboard);
      }
    });

    forEachDeviceAndScale('summary', (tester, device, scale) async {
      await useDevice(tester, device);
      await Harness().open(tester, '/conversation/s1/summary', scale: scale);
      expect(tester.takeException(), isNull);
      await tester.scrollUntilVisible(find.byKey(const Key('summary-done')), 200);
      expect(tester.takeException(), isNull);
      expectWithinSafeArea(tester, find.byKey(const Key('summary-done')), device);
    });

    testWidgets('tablet shows the chat and the session panel side by side', (tester) async {
      await useDevice(tester, tabletLandscape);
      await Harness().open(tester, '/conversation/c1');
      final chat = tester.getRect(find.byKey(const Key('conversation-messages')));
      final info = tester.getRect(find.byKey(const Key('conversation-info')));
      expect(info.left, greaterThanOrEqualTo(chat.right));

      await useDevice(tester, smallPhone);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('conversation-info')), findsNothing);
    });
  });
}
