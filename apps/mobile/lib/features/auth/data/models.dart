import 'package:equatable/equatable.dart';

/// The signed-in user (`MeResponse`).
class AuthUser extends Equatable {
  const AuthUser({
    required this.id,
    required this.name,
    required this.email,
    required this.role,
    this.organizationName,
  });

  factory AuthUser.fromJson(Map<String, dynamic> json) => AuthUser(
    id: json['id'] as String,
    name: json['name'] as String,
    email: json['email'] as String,
    role: json['role'] as String,
    organizationName: (json['organization'] as Map<String, dynamic>?)?['name'] as String?,
  );

  final String id;
  final String name;
  final String email;
  final String role;
  final String? organizationName;

  @override
  List<Object?> get props => [id, name, email, role, organizationName];
}

/// `TokenResponse` for mobile clients (refresh token in the body).
class AuthTokens {
  const AuthTokens({required this.accessToken, required this.refreshToken, required this.user});

  factory AuthTokens.fromJson(Map<String, dynamic> json) => AuthTokens(
    accessToken: json['access_token'] as String,
    refreshToken: json['refresh_token'] as String,
    user: AuthUser.fromJson(json['user'] as Map<String, dynamic>),
  );

  final String accessToken;
  final String refreshToken;
  final AuthUser user;
}

sealed class AuthFailure implements Exception {
  const AuthFailure();
}

final class InvalidCredentials extends AuthFailure {
  const InvalidCredentials();
}

final class RateLimited extends AuthFailure {
  const RateLimited(this.retryAfter);
  final Duration retryAfter;
}

final class NetworkFailure extends AuthFailure {
  const NetworkFailure();
}
