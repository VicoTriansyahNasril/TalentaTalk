import 'package:dio/dio.dart';

import '../auth/session.dart';

/// Adds the bearer token and, on a 401, refreshes once and retries.
class AuthInterceptor extends Interceptor {
  AuthInterceptor(this._session, this._dio);

  final Session _session;
  final Dio _dio;
  static const _retried = 'auth_retried';

  @override
  void onRequest(RequestOptions options, RequestInterceptorHandler handler) {
    final token = _session.accessToken;
    if (token != null) options.headers['Authorization'] = 'Bearer $token';
    handler.next(options);
  }

  @override
  Future<void> onError(DioException err, ErrorInterceptorHandler handler) async {
    final options = err.requestOptions;
    final isAuthCall = options.path.startsWith('/v1/auth/');
    if (err.response?.statusCode != 401 || isAuthCall || options.extra[_retried] == true) {
      return handler.next(err);
    }
    try {
      final tokens = await _session.refresh();
      if (tokens == null) {
        _session.expire();
        return handler.next(err);
      }
      options
        ..extra[_retried] = true
        ..headers['Authorization'] = 'Bearer ${tokens.accessToken}';
      handler.resolve(await _dio.fetch<dynamic>(options));
    } on DioException catch (e) {
      handler.next(e);
    } catch (_) {
      handler.next(err);
    }
  }
}
