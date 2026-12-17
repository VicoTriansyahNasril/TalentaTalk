import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:go_router/go_router.dart';

import '../features/auth/presentation/auth_bloc.dart';
import '../features/auth/presentation/login_page.dart';
import '../features/home/presentation/home_page.dart';
import '../features/practice/data/models.dart';
import '../features/practice/presentation/category_items_page.dart';
import '../features/practice/presentation/practice_home_page.dart';
import '../features/practice/presentation/practice_item_page.dart';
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
    GoRoute(path: '/practice', builder: (context, state) => const PracticeHomePage()),
    // The item travels as `extra`; without it (e.g. restored deep link) go back to the list.
    GoRoute(
      path: '/practice/item',
      redirect: (context, state) => state.extra is PracticeItem ? null : '/practice',
      builder: (context, state) => PracticeItemPage(item: state.extra! as PracticeItem),
    ),
    GoRoute(
      path: '/practice/:kind/:category',
      builder: (context, state) => CategoryItemsPage(
        kind: PronunciationKind.parse(state.pathParameters['kind']!),
        category: state.pathParameters['category']!,
      ),
    ),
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
