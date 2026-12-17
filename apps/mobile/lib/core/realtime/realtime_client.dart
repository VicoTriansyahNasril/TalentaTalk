import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/widgets.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../auth/session.dart';
import '../config/env.dart';
import 'events.dart';

/// Realtime events of the signed-in user. Events are hints: screens keep a (slower) polling
/// fallback and re-read state on [RealtimeReady].
abstract class RealtimeClient {
  Stream<RealtimeEvent> get events;

  /// Starts (or keeps) the connection; reconnects by itself until [disconnect].
  void connect();

  void disconnect();

  Future<void> dispose();

  /// The app's client, or `null` when none is provided (e.g. isolated widget tests).
  static RealtimeClient? maybeOf(BuildContext context) {
    try {
      return context.read<RealtimeClient>();
    } on ProviderNotFoundException {
      return null;
    }
  }
}

/// One open socket (an abstraction over `dart:io` [WebSocket] for tests).
abstract class RealtimeSocket {
  Stream<dynamic> get messages;

  /// Close code once the socket is closed (4001 = access token expired).
  int? get closeCode;

  Future<void> close();
}

typedef SocketConnector = Future<RealtimeSocket> Function(Uri url, Map<String, String> headers);

class _IoSocket implements RealtimeSocket {
  _IoSocket(this._socket);
  final WebSocket _socket;

  @override
  Stream<dynamic> get messages => _socket;
  @override
  int? get closeCode => _socket.closeCode;
  @override
  Future<void> close() => _socket.close();
}

Future<RealtimeSocket> _ioConnect(Uri url, Map<String, String> headers) async {
  final socket = await WebSocket.connect(url.toString(), headers: headers).timeout(const Duration(seconds: 10));
  socket.pingInterval = const Duration(seconds: 30);
  return _IoSocket(socket);
}

/// `GET /v1/ws` with the session's access token; reconnects with backoff (1 → 30 s) and refreshes
/// the token when the server closes with 4001.
class SocketRealtimeClient implements RealtimeClient {
  SocketRealtimeClient({
    required this._session,
    String baseUrl = Env.apiUrl,
    SocketConnector? connector,
    this.minBackoff = const Duration(seconds: 1),
    this.maxBackoff = const Duration(seconds: 30),
  }) : _url = wsUrl(baseUrl),
       _connect = connector ?? _ioConnect;

  static const tokenExpired = 4001;

  final Session _session;
  final Uri _url;
  final SocketConnector _connect;
  final Duration minBackoff;
  final Duration maxBackoff;
  final _events = StreamController<RealtimeEvent>.broadcast();
  bool _wanted = false;
  bool _running = false;
  RealtimeSocket? _socket;
  Completer<void>? _wake;

  /// `http://host:8200` → `ws://host:8200/v1/ws` (`https` → `wss`).
  static Uri wsUrl(String baseUrl) {
    final base = Uri.parse(baseUrl);
    return base.replace(scheme: base.scheme == 'https' ? 'wss' : 'ws', path: '${base.path}/v1/ws');
  }

  @override
  Stream<RealtimeEvent> get events => _events.stream;

  @override
  void connect() {
    _wanted = true;
    if (!_running) unawaited(_loop());
  }

  @override
  void disconnect() {
    _wanted = false;
    _socket?.close();
    final wake = _wake;
    if (wake != null && !wake.isCompleted) wake.complete();
    _wake = null;
  }

  Future<void> _loop() async {
    _running = true;
    var backoff = minBackoff;
    while (_wanted) {
      var refresh = false;
      try {
        var token = _session.accessToken;
        token ??= (await _session.refresh())?.accessToken;
        if (token == null) break; // signed out
        final socket = await _connect(_url, {'Authorization': 'Bearer $token'});
        _socket = socket;
        if (!_wanted) {
          await socket.close();
          break;
        }
        await for (final message in socket.messages) {
          if (message is! String) continue;
          backoff = minBackoff;
          final event = RealtimeEvent.parse(_decode(message));
          if (event != null && !_events.isClosed) _events.add(event);
        }
        refresh = socket.closeCode == tokenExpired;
      } on WebSocketException catch (e) {
        // Upgrade refused: 401 = the access token expired while the app was idle.
        refresh = e.httpStatusCode == 401;
      } on Object {
        // Unreachable server, timeout: retry after the backoff.
      }
      _socket = null;
      if (!_wanted) break;
      if (refresh) {
        try {
          await _session.refresh();
        } on Object {
          // Offline: keep the old token and retry later.
        }
      }
      await _sleep(backoff);
      backoff = backoff * 2 > maxBackoff ? maxBackoff : backoff * 2;
    }
    _running = false;
  }

  Object? _decode(String message) {
    try {
      return jsonDecode(message);
    } on FormatException {
      return null;
    }
  }

  Future<void> _sleep(Duration d) {
    final wake = _wake = Completer<void>();
    final timer = Timer(d, () {
      if (!wake.isCompleted) wake.complete();
    });
    return wake.future.whenComplete(timer.cancel);
  }

  @override
  Future<void> dispose() async {
    disconnect();
    await _events.close();
  }
}

/// Poll pacing with realtime hints: [wait] returns after [Duration] or as soon as a matching event
/// arrived (also one that arrived while the caller was busy fetching).
class EventSignal {
  EventSignal(Stream<RealtimeEvent>? events, bool Function(RealtimeEvent) matches) {
    _sub = events?.listen((e) {
      if (!matches(e)) return;
      _pending = true;
      final waiter = _waiter;
      if (waiter != null && !waiter.isCompleted) waiter.complete();
    });
  }

  StreamSubscription<RealtimeEvent>? _sub;
  Completer<void>? _waiter;
  bool _pending = false;

  Future<void> wait(Duration delay) async {
    if (_pending) {
      _pending = false;
      return;
    }
    final waiter = _waiter = Completer<void>();
    final timer = Timer(delay, () {
      if (!waiter.isCompleted) waiter.complete();
    });
    await waiter.future;
    timer.cancel();
    _pending = false;
  }

  Future<void> cancel() async {
    await _sub?.cancel();
    final waiter = _waiter;
    if (waiter != null && !waiter.isCompleted) waiter.complete();
  }
}
