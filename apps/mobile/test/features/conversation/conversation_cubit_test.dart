import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/core/realtime/events.dart';
import 'package:talentatalk_mobile/features/conversation/data/conversation_repository.dart';
import 'package:talentatalk_mobile/features/conversation/data/models.dart';
import 'package:talentatalk_mobile/features/conversation/presentation/conversation_cubit.dart';

import '../../support/fakes.dart';
import '../../support/realtime.dart';
import 'support.dart';

Map<String, dynamic> j(String json) => jsonDecode(json) as Map<String, dynamic>;

void main() {
  late FakeRealtimeClient realtime;
  setUp(() => realtime = FakeRealtimeClient());
  tearDown(() => realtime.dispose());

  ConversationCubit cubit(RouteAdapter adapter, {FakeRecorder? recorder}) => ConversationCubit(
    repository: ConversationRepository(dioWith(adapter)),
    recorder: recorder,
    sessionId: 'c1',
    events: realtime.events,
    pollInterval: const Duration(minutes: 1),
    tick: const Duration(milliseconds: 10),
  );

  test('send text → pending → streamed deltas → reply with feedback', () async {
    final adapter = RouteAdapter({
      'GET /v1/conversations/c1': (_) async => jsonBody(conversationJson()),
      'POST /v1/conversations/c1/turns': (_) async => jsonBody(userTurnJson(status: 'queued'), 202),
    });
    final c = cubit(adapter);
    addTearDown(c.close);
    await c.load();
    expect(c.state.canSend, isTrue);

    await c.sendText('  i like it.  ');
    expect(c.state.waitingForReply, isTrue);
    expect(c.state.canSend, isFalse);
    expect(c.state.streaming, '');

    realtime.emit(const ConversationDelta(sessionId: 'c1', replyTo: 't2', delta: 'Thanks '));
    realtime.emit(const ConversationDelta(sessionId: 'other', replyTo: 'x', delta: 'Nope'));
    realtime.emit(const ConversationDelta(sessionId: 'c1', replyTo: 't2', delta: 'for sharing.'));
    await pumpEventQueue();
    expect(c.state.streaming, 'Thanks for sharing.');

    realtime.emit(const ConversationReset('c1', 't2'));
    await pumpEventQueue();
    expect(c.state.streaming, '');

    realtime.emit(ConversationReplied(sessionId: 'c1', userTurn: j(userTurnJson()), assistantTurn: j(replyTurnJson())));
    await pumpEventQueue();
    expect(c.state.streaming, isNull);
    expect(c.state.session!.turns.length, 3);
    expect(c.state.session!.turns[1].grammarIssues, hasLength(1));
    expect(c.state.canSend, isTrue);
  });

  test('a failed turn shows its message; a 409 refreshes the session', () async {
    var gets = 0;
    final adapter = RouteAdapter({
      'GET /v1/conversations/c1': (_) async {
        gets++;
        return jsonBody(conversationJson());
      },
      'POST /v1/conversations/c1/turns': (_) async =>
          jsonBody('{"status":409,"detail":"Tunggu balasan sebelumnya"}', 409),
    });
    final c = cubit(adapter);
    addTearDown(c.close);
    await c.load();
    await c.sendText('Hi.');
    expect(c.state.message, 'Tunggu balasan sebelumnya');
    expect(gets, 2);

    realtime.emit(
      ConversationFailed(
        'c1',
        j(turnJson(id: 't2', seq: 2, role: 'user', input: 'audio', status: 'failed', text: '', error: 'no_speech')),
      ),
    );
    await pumpEventQueue();
    expect(c.state.message, startsWith('Tidak ada suara'));
    expect(c.state.session!.turns.last.status, TurnStatus.failed);
  });

  test('record and upload an answer; transcript event fills the text', () async {
    final recorder = FakeRecorder();
    final adapter = RouteAdapter({
      'GET /v1/conversations/c1': (_) async => jsonBody(conversationJson()),
      'POST /v1/conversations/c1/turns': (_) async =>
          jsonBody(userTurnJson(status: 'queued', input: 'audio', text: ''), 202),
    });
    final c = cubit(adapter, recorder: recorder);
    addTearDown(c.close);
    await c.load();
    await c.startRecording();
    expect(c.state.phase, ChatPhase.recording);
    await c.stopRecording();
    expect(c.state.phase, ChatPhase.ready);
    expect(c.state.session!.turns.last.audio, isTrue);

    realtime.emit(ConversationTranscript('c1', j(userTurnJson(status: 'processing', input: 'audio', wpm: 120))));
    await pumpEventQueue();
    expect(c.state.session!.turns.last.text, 'i like it.');
    expect(c.state.session!.turns.last.wpm, 120);
  });

  test('microphone permission denied', () async {
    final c = cubit(
      RouteAdapter({'GET /v1/conversations/c1': (_) async => jsonBody(conversationJson())}),
      recorder: FakeRecorder(permission: false),
    );
    addTearDown(c.close);
    await c.load();
    await c.startRecording();
    expect(c.state.phase, ChatPhase.ready);
    expect(c.state.message, ConversationCubit.permissionDenied);
  });

  test('end → summarizing → completed event reloads the report', () async {
    var completed = false;
    final adapter = RouteAdapter({
      'GET /v1/conversations/c1': (_) async => jsonBody(
        completed ? conversationJson(status: 'completed', report: reportJson) : conversationJson(status: 'summarizing'),
      ),
      'POST /v1/conversations/c1/end': (_) async => jsonBody(conversationJson(status: 'summarizing')),
    });
    final c = cubit(adapter);
    addTearDown(c.close);
    await c.load();
    expect(await c.end(), isTrue);
    expect(c.state.session!.status, ConversationStatus.summarizing);
    expect(c.state.active, isFalse);
    completed = true;
    realtime.emit(const ConversationCompleted('c1'));
    await pumpEventQueue();
    expect(c.state.session!.report!.avgWpm, 118.4);
  });
}
