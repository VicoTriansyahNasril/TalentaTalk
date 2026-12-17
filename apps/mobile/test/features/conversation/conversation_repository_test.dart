import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/features/conversation/data/conversation_repository.dart';
import 'package:talentatalk_mobile/features/conversation/data/models.dart';
import 'package:talentatalk_mobile/features/exams/data/models.dart' show Level;
import 'package:talentatalk_mobile/features/practice/data/models.dart';

import '../../support/fakes.dart';
import 'support.dart';

void main() {
  test('topics filter by level', () async {
    final adapter = RouteAdapter({'GET /v1/catalog/conversation-topics': (_) async => jsonBody(topicsJson)});
    final topics = await ConversationRepository(dioWith(adapter)).topics(level: Level.beginner);
    expect(topics.first.title, 'Remote work');
    expect(topics.last.level, Level.intermediate);
    expect(adapter.calls.single.queryParameters, {'level': 'beginner'});
  });

  test('start and parse a session with turns and report', () async {
    final adapter = RouteAdapter({
      'POST /v1/conversations': (o) async {
        expect(o.data, {'kind': 'conversation', 'topic_id': 'tp1'});
        return jsonBody(
          conversationJson(
            status: 'completed',
            turns: [turnJson(), userTurnJson(wpm: 118.4), replyTurnJson()],
            report: reportJson,
          ),
          201,
        );
      },
    });
    final s = await ConversationRepository(dioWith(adapter)).start(ConversationKind.conversation, topicId: 'tp1');
    expect(s.status, ConversationStatus.completed);
    expect(s.turns.length, 3);
    final user = s.turns[1];
    expect(user.isUser, isTrue);
    expect(user.wpm, 118.4);
    expect(user.grammarIssues.single.suggestion, 'I');
    expect(isTestModel(user.modelVersion), isTrue);
    expect(s.turns[2].replyTo, 't2');
    expect(s.report!.avgWpm, 118.4);
    expect(s.report!.feedback!.strengths, ['Menyelesaikan 2 giliran bicara']);
    expect(s.pendingReply, isFalse);
  });

  test('turns are sent as multipart text or audio', () async {
    final adapter = RouteAdapter({
      'POST /v1/conversations/c1/turns': (_) async => jsonBody(userTurnJson(status: 'queued'), 202),
    });
    final repo = ConversationRepository(dioWith(adapter));
    final turn = await repo.sendText('c1', 'Hello.');
    expect(turn.pending, isTrue);
    final form = adapter.calls.last.data as FormData;
    expect(form.fields.single.key, 'text');
    expect(form.fields.single.value, 'Hello.');
  });

  test('errors map to failures with the server message', () async {
    final adapter = RouteAdapter({
      'POST /v1/conversations/c1/turns': (_) async =>
          jsonBody('{"status":409,"detail":"Tunggu balasan sebelumnya"}', 409),
      'POST /v1/conversations': (_) async =>
          jsonBody('{"status":404,"detail":"Pertanyaan wawancara belum tersedia"}', 404),
    });
    final repo = ConversationRepository(dioWith(adapter));
    await expectLater(
      repo.sendText('c1', 'x'),
      throwsA(isA<ConflictFailure>().having((f) => f.message, 'message', 'Tunggu balasan sebelumnya')),
    );
    await expectLater(
      repo.start(ConversationKind.interview),
      throwsA(isA<NotAvailable>().having((f) => f.message, 'message', 'Pertanyaan wawancara belum tersedia')),
    );
  });

  test('history pages', () async {
    final adapter = RouteAdapter({'GET /v1/conversations': (_) async => jsonBody(conversationHistoryJson())});
    final page = await ConversationRepository(dioWith(adapter)).history(kind: ConversationKind.conversation);
    expect(page.items.single.avgWpm, 118.4);
    expect(adapter.calls.single.queryParameters['kind'], 'conversation');
  });
}
