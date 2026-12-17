import 'dart:async';
import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/core/auth/session.dart';
import 'package:talentatalk_mobile/core/realtime/events.dart';
import 'package:talentatalk_mobile/core/realtime/realtime_client.dart';

import '../support/fakes.dart';

class FakeSocket implements RealtimeSocket {
  final controller = StreamController<dynamic>();
  @override
  int? closeCode;

  @override
  Stream<dynamic> get messages => controller.stream;

  void send(Map<String, Object?> json) => controller.add(jsonEncode(json));

  Future<void> end(int code) async {
    closeCode = code;
    await controller.close();
  }

  @override
  Future<void> close() async {
    if (!controller.isClosed) await controller.close();
  }
}

void main() {
  group('RealtimeEvent.parse', () {
    test('known events', () {
      final a = RealtimeEvent.parse({'type': 'attempt.updated', 'attempt_id': 'a1', 'status': 'done', 'score': 75});
      expect(a, isA<AttemptUpdated>().having((e) => e.score, 'score', 75.0));
      expect(RealtimeEvent.parse({'type': 'exam_session.completed', 'session_id': 'x1'}), isA<ExamSessionCompleted>());
      final d = RealtimeEvent.parse({
        'type': 'conversation.delta',
        'session_id': 's1',
        'reply_to': 't1',
        'delta': 'Hi ',
      });
      expect(d, isA<ConversationDelta>().having((e) => e.delta, 'delta', 'Hi '));
      final r = RealtimeEvent.parse({
        'type': 'conversation.reply',
        'session_id': 's1',
        'user_turn': {'id': 't1'},
        'assistant_turn': {'id': 't2'},
      });
      expect(r, isA<ConversationReplied>().having((e) => e.assistantTurn['id'], 'assistant', 't2'));
      expect(RealtimeEvent.parse({'type': 'ready'}), isA<RealtimeReady>());
    });

    test('unknown or malformed messages are ignored', () {
      expect(RealtimeEvent.parse({'type': 'future.event'}), isNull);
      expect(RealtimeEvent.parse({'type': 'attempt.updated'}), isNull);
      expect(RealtimeEvent.parse('nope'), isNull);
    });
  });

  test('ws url follows the API url', () {
    expect(SocketRealtimeClient.wsUrl('http://localhost:8200').toString(), 'ws://localhost:8200/v1/ws');
    expect(SocketRealtimeClient.wsUrl('https://api.example.com').toString(), 'wss://api.example.com/v1/ws');
  });

  group('SocketRealtimeClient', () {
    late RouteAdapter adapter;
    late Session session;
    setUp(() {
      adapter = RouteAdapter({
        'POST /v1/auth/refresh': (_) async => jsonBody(tokenJson(access: 'access-2', refresh: 'refresh-2')),
      });
      session = Session(authDio: dioWith(adapter), storage: MemoryTokenStorage('refresh-1'))..accessToken = 'access-1';
    });

    test('forwards events, reconnects, and refreshes the token after 4001', () async {
      final sockets = <FakeSocket>[];
      final headers = <String>[];
      final client = SocketRealtimeClient(
        session: session,
        baseUrl: 'http://api.test',
        minBackoff: Duration.zero,
        connector: (url, h) async {
          expect(url.toString(), 'ws://api.test/v1/ws');
          headers.add(h['Authorization']!);
          final s = FakeSocket();
          sockets.add(s);
          return s;
        },
      );
      addTearDown(client.dispose);
      final events = <RealtimeEvent>[];
      client.events.listen(events.add);
      client.connect();
      await pumpEventQueue();
      sockets.first.send({'type': 'ready'});
      sockets.first.send({'type': 'exam_session.completed', 'session_id': 'x1'});
      sockets.first.controller.add('not json');
      await pumpEventQueue();
      expect(events.map((e) => e.runtimeType), [RealtimeReady, ExamSessionCompleted]);

      await sockets.first.end(SocketRealtimeClient.tokenExpired);
      await pumpEventQueue();
      expect(adapter.count('POST /v1/auth/refresh'), 1);
      expect(headers, ['Bearer access-1', 'Bearer access-2']);

      // Any other close: reconnect without refreshing.
      await sockets.last.end(1006);
      await pumpEventQueue();
      expect(sockets.length, 3);
      expect(adapter.count('POST /v1/auth/refresh'), 1);

      client.disconnect();
      await pumpEventQueue();
      expect(sockets.length, 3);
    });

    test('does not connect without a session', () async {
      var connects = 0;
      final client = SocketRealtimeClient(
        session: Session(authDio: dioWith(RouteAdapter({})), storage: MemoryTokenStorage()),
        connector: (_, _) async {
          connects++;
          return FakeSocket();
        },
      );
      addTearDown(client.dispose);
      client.connect();
      await pumpEventQueue();
      expect(connects, 0);
    });
  });

  test('EventSignal wakes early on a matching event, also one that came earlier', () async {
    final events = StreamController<RealtimeEvent>.broadcast();
    addTearDown(events.close);
    final signal = EventSignal(events.stream, (e) => e is ExamSessionCompleted && e.sessionId == 'x1');
    addTearDown(signal.cancel);
    final watch = Stopwatch()..start();
    final waiting = signal.wait(const Duration(seconds: 5));
    events.add(const ExamSessionCompleted('other'));
    events.add(const ExamSessionCompleted('x1'));
    await waiting;
    expect(watch.elapsed, lessThan(const Duration(seconds: 1)));

    events.add(const ExamSessionCompleted('x1'));
    await pumpEventQueue();
    await signal.wait(const Duration(seconds: 5));
    expect(watch.elapsed, lessThan(const Duration(seconds: 1)));
  });
}
