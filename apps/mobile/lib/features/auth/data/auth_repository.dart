import 'package:dio/dio.dart';

import '../../../core/auth/session.dart';
import 'models.dart';

class AuthRepository {
  AuthRepository({required Dio authDio, required this._session}) : _dio = authDio;

  final Dio _dio;
  final Session _session;

  Stream<void> get expired => _session.expired;

  /// Throws [AuthFailure] when sign-in fails.
  Future<AuthUser> login(String email, String password) async {
    try {
      final res = await _dio.post<Map<String, dynamic>>(
        '/v1/auth/login',
        data: {'email': email.trim(), 'password': password},
      );
      final tokens = AuthTokens.fromJson(res.data!);
      await _session.save(tokens);
      return tokens.user;
    } on DioException catch (e) {
      switch (e.response?.statusCode) {
        case 401:
          throw const InvalidCredentials();
        case 429:
          final seconds = int.tryParse(e.response?.headers.value('retry-after') ?? '') ?? 60;
          throw RateLimited(Duration(seconds: seconds));
        default:
          throw const NetworkFailure();
      }
    }
  }

  /// Resumes a stored session; `null` when the user must sign in.
  Future<AuthUser?> restore() async => (await _session.refresh())?.user;

  /// Revokes the refresh-token family server-side (best effort) and forgets it locally.
  Future<void> logout() async {
    final refreshToken = await _session.storedRefreshToken();
    try {
      if (refreshToken != null) await _dio.post<void>('/v1/auth/logout', data: {'refresh_token': refreshToken});
    } on DioException catch (_) {
      // Local sign-out must succeed even offline.
    } finally {
      await _session.clear();
    }
  }
}
