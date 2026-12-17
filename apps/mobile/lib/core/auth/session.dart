import 'dart:async';

import 'package:dio/dio.dart';

import '../../features/auth/data/models.dart';
import '../storage/token_storage.dart';

/// Holds the access token in memory and the refresh token in secure storage.
///
/// [refresh] is single-flight: concurrent callers share one network request,
/// so a burst of 401s rotates the refresh token exactly once.
class Session {
  Session({required Dio authDio, required this._storage}) : _dio = authDio;

  final Dio _dio;
  final TokenStorage _storage;
  final _expired = StreamController<void>.broadcast();
  Future<AuthTokens?>? _inFlight;

  String? accessToken;

  /// Fires when the refresh token is rejected and the user must sign in again.
  Stream<void> get expired => _expired.stream;

  Future<void> save(AuthTokens tokens) async {
    accessToken = tokens.accessToken;
    await _storage.writeRefreshToken(tokens.refreshToken);
  }

  Future<String?> storedRefreshToken() => _storage.readRefreshToken();

  Future<void> clear() async {
    accessToken = null;
    await _storage.clear();
  }

  /// Returns fresh tokens, or `null` when there is no valid refresh token.
  /// Network errors are rethrown as [NetworkFailure] and keep the stored token.
  Future<AuthTokens?> refresh() => _inFlight ??= _refresh().whenComplete(() => _inFlight = null);

  Future<AuthTokens?> _refresh() async {
    final token = await _storage.readRefreshToken();
    if (token == null) return null;
    try {
      final res = await _dio.post<Map<String, dynamic>>('/v1/auth/refresh', data: {'refresh_token': token});
      final tokens = AuthTokens.fromJson(res.data!);
      await save(tokens);
      return tokens;
    } on DioException catch (e) {
      if (e.response?.statusCode == 401) {
        await clear();
        return null;
      }
      throw const NetworkFailure();
    }
  }

  /// Called by the network layer when an authenticated call cannot recover.
  void expire() {
    accessToken = null;
    _expired.add(null);
  }

  Future<void> dispose() => _expired.close();
}
