import 'package:dio/dio.dart';

import '../auth/session.dart';
import '../config/env.dart';
import 'auth_interceptor.dart';

BaseOptions _options(String baseUrl) => BaseOptions(
  baseUrl: baseUrl,
  connectTimeout: const Duration(seconds: 5),
  receiveTimeout: const Duration(seconds: 15),
  headers: {'Accept': 'application/json', 'X-Client': 'mobile'},
);

/// Plain client for unauthenticated calls (health, login, refresh, logout).
Dio createApiClient({String baseUrl = Env.apiUrl}) => Dio(_options(baseUrl));

/// Client for authenticated calls: bearer token plus refresh-and-retry on 401.
Dio createAuthedClient(Session session, {String baseUrl = Env.apiUrl}) {
  final dio = Dio(_options(baseUrl));
  dio.interceptors.add(AuthInterceptor(session, dio));
  return dio;
}
