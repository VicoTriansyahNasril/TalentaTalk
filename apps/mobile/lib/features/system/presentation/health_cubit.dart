import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/health_repository.dart';

sealed class HealthState extends Equatable {
  const HealthState();
  @override
  List<Object?> get props => [];
}

final class HealthChecking extends HealthState {
  const HealthChecking();
}

final class HealthOnline extends HealthState {
  const HealthOnline(this.version);
  final String version;
  @override
  List<Object?> get props => [version];
}

final class HealthOffline extends HealthState {
  const HealthOffline();
}

class HealthCubit extends Cubit<HealthState> {
  HealthCubit(this._repository) : super(const HealthChecking());

  final HealthRepository _repository;

  Future<void> check() async {
    emit(const HealthChecking());
    try {
      final health = await _repository.fetch();
      emit(HealthOnline(health.version));
    } catch (_) {
      emit(const HealthOffline());
    }
  }
}
