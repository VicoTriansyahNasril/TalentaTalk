import 'package:go_router/go_router.dart';

import '../features/auth/presentation/login_page.dart';
import '../features/home/presentation/home_page.dart';

GoRouter createRouter() => GoRouter(
  routes: [
    GoRoute(path: '/', builder: (context, state) => const HomePage()),
    GoRoute(path: '/login', builder: (context, state) => const LoginPage()),
  ],
);
