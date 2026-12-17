import 'dart:async';

import 'package:talentatalk_mobile/core/realtime/events.dart';
import 'package:talentatalk_mobile/core/realtime/realtime_client.dart';

/// Realtime double: tests push events with [emit].
class FakeRealtimeClient implements RealtimeClient {
  final _events = StreamController<RealtimeEvent>.broadcast();
  int connects = 0;
  int disconnects = 0;

  void emit(RealtimeEvent event) => _events.add(event);

  @override
  Stream<RealtimeEvent> get events => _events.stream;

  @override
  void connect() => connects++;

  @override
  void disconnect() => disconnects++;

  @override
  Future<void> dispose() => _events.close();
}
