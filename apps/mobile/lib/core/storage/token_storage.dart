import 'package:flutter_secure_storage/flutter_secure_storage.dart';

/// Keeps auth tokens in the platform keystore/keychain (used from M1).
class TokenStorage {
  TokenStorage([FlutterSecureStorage? storage]) : _storage = storage ?? const FlutterSecureStorage();

  final FlutterSecureStorage _storage;
  static const _refreshKey = 'refresh_token';

  Future<String?> readRefreshToken() => _storage.read(key: _refreshKey);
  Future<void> writeRefreshToken(String token) => _storage.write(key: _refreshKey, value: token);
  Future<void> clear() => _storage.delete(key: _refreshKey);
}
