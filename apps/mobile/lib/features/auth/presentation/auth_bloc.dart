import 'dart:async';

import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/auth_repository.dart';
import '../data/models.dart';

sealed class AuthEvent {
  const AuthEvent();
}

final class AuthStarted extends AuthEvent {
  const AuthStarted();
}

final class LoginSubmitted extends AuthEvent {
  const LoginSubmitted(this.email, this.password);
  final String email;
  final String password;
}

final class LogoutRequested extends AuthEvent {
  const LogoutRequested();
}

final class _SessionExpired extends AuthEvent {
  const _SessionExpired();
}

sealed class AuthState extends Equatable {
  const AuthState();
  @override
  List<Object?> get props => [];
}

final class AuthUnknown extends AuthState {
  const AuthUnknown();
}

final class Unauthenticated extends AuthState {
  const Unauthenticated({this.message, this.submitting = false});
  final String? message;
  final bool submitting;
  @override
  List<Object?> get props => [message, submitting];
}

final class Authenticated extends AuthState {
  const Authenticated(this.user);
  final AuthUser user;
  @override
  List<Object?> get props => [user];
}

abstract final class AuthMessages {
  static const invalid = 'Email atau password salah.';
  static const network = 'Tidak dapat terhubung ke server. Periksa koneksi Anda.';
  static const expired = 'Sesi berakhir, silakan masuk kembali.';
  static String rateLimited(Duration wait) =>
      'Terlalu banyak percobaan. Coba lagi dalam ${(wait.inSeconds / 60).ceil()} menit.';
}

class AuthBloc extends Bloc<AuthEvent, AuthState> {
  AuthBloc(this._repository) : super(const AuthUnknown()) {
    on<AuthStarted>(_onStarted);
    on<LoginSubmitted>(_onLogin);
    on<LogoutRequested>(_onLogout);
    on<_SessionExpired>((_, emit) => emit(const Unauthenticated(message: AuthMessages.expired)));
    _expiry = _repository.expired.listen((_) => add(const _SessionExpired()));
  }

  final AuthRepository _repository;
  late final StreamSubscription<void> _expiry;

  Future<void> _onStarted(AuthStarted event, Emitter<AuthState> emit) async {
    try {
      final user = await _repository.restore();
      emit(user == null ? const Unauthenticated() : Authenticated(user));
    } on AuthFailure {
      emit(const Unauthenticated(message: AuthMessages.network));
    }
  }

  Future<void> _onLogin(LoginSubmitted event, Emitter<AuthState> emit) async {
    emit(const Unauthenticated(submitting: true));
    try {
      emit(Authenticated(await _repository.login(event.email, event.password)));
    } on AuthFailure catch (failure) {
      emit(
        Unauthenticated(
          message: switch (failure) {
            InvalidCredentials() => AuthMessages.invalid,
            RateLimited(:final retryAfter) => AuthMessages.rateLimited(retryAfter),
            NetworkFailure() => AuthMessages.network,
          },
        ),
      );
    }
  }

  Future<void> _onLogout(LogoutRequested event, Emitter<AuthState> emit) async {
    await _repository.logout();
    emit(const Unauthenticated());
  }

  @override
  Future<void> close() async {
    await _expiry.cancel();
    return super.close();
  }
}
