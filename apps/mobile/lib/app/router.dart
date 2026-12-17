import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:go_router/go_router.dart';

import '../features/auth/presentation/auth_bloc.dart';
import '../features/auth/presentation/login_page.dart';
import '../features/home/presentation/home_page.dart';
import 'splash_page.dart';

GoRouter createRouter(AuthBloc auth) => GoRouter(
  refreshListenable: _StreamListenable(auth.stream),
  redirect: (context, state) {
    final at = state.matchedLocation;
    return switch (auth.state) {
      AuthUnknown() => at == '/splash' ? null : '/splash',
      Unauthenticated() => at == '/login' ? null : '/login',
      Authenticated() => (at == '/login' || at == '/splash') ? '/' : null,
    };
  },
  routes: [
    GoRoute(path: '/', builder: (context, state) => const HomePage()),
    GoRoute(path: '/login', builder: (context, state) => const LoginPage()),
    GoRoute(path: '/splash', builder: (context, state) => const SplashPage()),
  ],
);

class _StreamListenable extends ChangeNotifier {
  _StreamListenable(Stream<dynamic> stream) {
    _sub = stream.listen((_) => notifyListeners());
  }

  late final StreamSubscription<dynamic> _sub;

  @override
  void dispose() {
    _sub.cancel();
    super.dispose();
  }
}
