import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:go_router/go_router.dart';

import '../features/auth/presentation/auth_bloc.dart';
import '../features/auth/presentation/login_page.dart';
import '../features/conversation/presentation/conversation_home_page.dart';
import '../features/conversation/presentation/conversation_page.dart';
import '../features/conversation/presentation/conversation_summary_page.dart';
import '../features/exams/presentation/exam_history_page.dart';
import '../features/exams/presentation/exam_list_page.dart';
import '../features/exams/presentation/exam_result_page.dart';
import '../features/exams/presentation/exam_run_page.dart';
import '../features/exams/presentation/onboarding_page.dart';
import '../features/home/presentation/home_page.dart';
import '../features/practice/data/models.dart';
import '../features/practice/presentation/category_items_page.dart';
import '../features/practice/presentation/practice_home_page.dart';
import '../features/practice/presentation/practice_item_page.dart';
import '../features/profile/presentation/history_page.dart';
import '../features/profile/presentation/profile_page.dart';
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
    GoRoute(path: '/onboarding', builder: (context, state) => const OnboardingPage()),
    GoRoute(path: '/exams', builder: (context, state) => const ExamListPage()),
    GoRoute(path: '/exams/history', builder: (context, state) => const ExamHistoryPage()),
    GoRoute(
      path: '/exams/session/:id',
      builder: (context, state) => ExamRunPage(sessionId: state.pathParameters['id']!),
    ),
    GoRoute(
      path: '/exams/result/:id',
      builder: (context, state) => ExamResultPage(sessionId: state.pathParameters['id']!),
    ),
    GoRoute(path: '/profile', builder: (context, state) => const ProfilePage()),
    GoRoute(path: '/history', builder: (context, state) => const HistoryPage()),
    GoRoute(path: '/conversation', builder: (context, state) => const ConversationHomePage()),
    GoRoute(
      path: '/conversation/:id',
      builder: (context, state) => ConversationPage(sessionId: state.pathParameters['id']!),
    ),
    GoRoute(
      path: '/conversation/:id/summary',
      builder: (context, state) => ConversationSummaryPage(sessionId: state.pathParameters['id']!),
    ),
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
