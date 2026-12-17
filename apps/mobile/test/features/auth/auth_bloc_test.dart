import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/core/auth/session.dart';
import 'package:talentatalk_mobile/features/auth/data/auth_repository.dart';
import 'package:talentatalk_mobile/features/auth/presentation/auth_bloc.dart';

import '../../support/fakes.dart';

/// Lets the fake HTTP round trip (and secure-storage writes) finish before asserting.
/// Generous on purpose: 20 ms was flaky when test files run in parallel on a busy machine.
const _io = Duration(milliseconds: 300);

void main() {
  late MemoryTokenStorage storage;
  late RouteAdapter adapter;
  late Session session;
  late AuthRepository repo;

  setUp(() {
    storage = MemoryTokenStorage();
    adapter = RouteAdapter({});
    final dio = dioWith(adapter);
    session = Session(authDio: dio, storage: storage);
    repo = AuthRepository(authDio: dio, session: session);
  });

  blocTest<AuthBloc, AuthState>(
    'start without stored token is unauthenticated',
    build: () => AuthBloc(repo),
    wait: _io,
    act: (b) => b.add(const AuthStarted()),
    expect: () => [const Unauthenticated()],
  );

  blocTest<AuthBloc, AuthState>(
    'start with stored token restores the user',
    setUp: () {
      storage.token = 'refresh-0';
      adapter.routes['POST /v1/auth/refresh'] = (_) async => jsonBody(tokenJson());
    },
    build: () => AuthBloc(repo),
    wait: _io,
    act: (b) => b.add(const AuthStarted()),
    expect: () => [isA<Authenticated>().having((s) => s.user.name, 'name', 'Sari')],
    verify: (_) => expect(session.accessToken, 'access-1'),
  );

  blocTest<AuthBloc, AuthState>(
    'successful login stores tokens',
    setUp: () => adapter.routes['POST /v1/auth/login'] = (_) async => jsonBody(tokenJson()),
    build: () => AuthBloc(repo),
    wait: _io,
    act: (b) => b.add(const LoginSubmitted(' sari@example.com ', 'rahasia123')),
    expect: () => [const Unauthenticated(submitting: true), isA<Authenticated>()],
    verify: (_) {
      expect(storage.token, 'refresh-1');
      expect((adapter.calls.single.data as Map)['email'], 'sari@example.com');
    },
  );

  blocTest<AuthBloc, AuthState>(
    'wrong password shows Indonesian message',
    setUp: () => adapter.routes['POST /v1/auth/login'] = (_) async => jsonBody('{"status":401}', 401),
    build: () => AuthBloc(repo),
    wait: _io,
    act: (b) => b.add(const LoginSubmitted('sari@example.com', 'salah')),
    expect: () => [const Unauthenticated(submitting: true), const Unauthenticated(message: AuthMessages.invalid)],
  );

  blocTest<AuthBloc, AuthState>(
    'rate limit shows minutes from Retry-After',
    setUp: () => adapter.routes['POST /v1/auth/login'] = (_) async => jsonBody('{"status":429}', 429, {
      'retry-after': ['600'],
    }),
    build: () => AuthBloc(repo),
    wait: _io,
    act: (b) => b.add(const LoginSubmitted('sari@example.com', 'salah')),
    expect: () => [
      const Unauthenticated(submitting: true),
      const Unauthenticated(message: 'Terlalu banyak percobaan. Coba lagi dalam 10 menit.'),
    ],
  );

  blocTest<AuthBloc, AuthState>(
    'logout revokes server-side and clears storage',
    setUp: () {
      storage.token = 'refresh-1';
      adapter.routes['POST /v1/auth/logout'] = (_) async => jsonBody('', 204);
    },
    build: () => AuthBloc(repo),
    wait: _io,
    act: (b) => b.add(const LogoutRequested()),
    expect: () => [const Unauthenticated()],
    verify: (_) {
      expect(storage.token, isNull);
      expect((adapter.calls.single.data as Map)['refresh_token'], 'refresh-1');
    },
  );

  blocTest<AuthBloc, AuthState>(
    'session expiry returns to login with a notice',
    build: () => AuthBloc(repo),
    wait: _io,
    act: (b) => session.expire(),
    expect: () => [const Unauthenticated(message: AuthMessages.expired)],
  );
}
