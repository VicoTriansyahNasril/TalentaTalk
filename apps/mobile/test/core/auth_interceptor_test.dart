import 'dart:async';

import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/core/auth/session.dart';
import 'package:talentatalk_mobile/core/network/auth_interceptor.dart';

import '../support/fakes.dart';

void main() {
  late MemoryTokenStorage storage;
  late RouteAdapter adapter;
  late Session session;
  late Dio api;
  late Completer<void> refreshGate;

  setUp(() {
    storage = MemoryTokenStorage('refresh-0');
    refreshGate = Completer<void>();
    adapter = RouteAdapter({
      'POST /v1/auth/refresh': (o) async {
        await refreshGate.future;
        return (o.data as Map)['refresh_token'] == 'refresh-0'
            ? jsonBody(tokenJson(access: 'access-new', refresh: 'refresh-1'))
            : jsonBody('{"title":"Unauthorized","status":401}', 401);
      },
      'GET /v1/me': (o) async => o.headers['Authorization'] == 'Bearer access-new'
          ? jsonBody('{"ok":true}')
          : jsonBody('{"title":"Unauthorized","status":401}', 401),
    });
    session = Session(authDio: dioWith(adapter), storage: storage)..accessToken = 'access-old';
    api = dioWith(adapter);
    api.interceptors.add(AuthInterceptor(session, api));
  });

  test('concurrent 401s trigger exactly one refresh and all calls retry', () async {
    final calls = Future.wait([api.get<dynamic>('/v1/me'), api.get<dynamic>('/v1/me'), api.get<dynamic>('/v1/me')]);
    await Future<void>.delayed(Duration.zero);
    refreshGate.complete();
    final results = await calls;

    expect(results.map((r) => r.statusCode), everyElement(200));
    expect(adapter.count('POST /v1/auth/refresh'), 1);
    expect(session.accessToken, 'access-new');
    expect(storage.token, 'refresh-1');
  });

  test('rejected refresh token expires the session and clears storage', () async {
    storage.token = 'stolen';
    refreshGate.complete();
    final expired = expectLater(session.expired, emits(null));

    await expectLater(api.get<dynamic>('/v1/me'), throwsA(isA<DioException>()));
    await expired;
    expect(storage.token, isNull);
    expect(session.accessToken, isNull);
  });

  test('auth endpoints are never retried', () async {
    refreshGate.complete();
    adapter.routes['POST /v1/auth/login'] = (_) async => jsonBody('{"status":401}', 401);
    await expectLater(api.post<dynamic>('/v1/auth/login'), throwsA(isA<DioException>()));
    expect(adapter.count('POST /v1/auth/refresh'), 0);
  });
}
