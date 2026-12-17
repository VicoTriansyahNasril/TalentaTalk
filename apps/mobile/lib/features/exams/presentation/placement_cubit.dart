import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../practice/data/models.dart';
import '../data/exam_repository.dart';
import '../data/models.dart';

sealed class PlacementViewState extends Equatable {
  const PlacementViewState();
  @override
  List<Object?> get props => [];
}

final class PlacementLoading extends PlacementViewState {
  const PlacementLoading();
}

final class PlacementLoaded extends PlacementViewState {
  const PlacementLoaded(this.status);
  final PlacementStatus status;
  @override
  List<Object?> get props => [status];
}

final class PlacementError extends PlacementViewState {
  const PlacementError(this.message);
  final String message;
  @override
  List<Object?> get props => [message];
}

/// The talent's pre-test state on the home screen; decides when onboarding opens by itself.
class PlacementCubit extends Cubit<PlacementViewState> {
  PlacementCubit(this._repository) : super(const PlacementLoading());

  final ExamRepository _repository;
  bool _onboardingShown = false;

  Future<void> load() async {
    if (state is! PlacementLoaded) emit(const PlacementLoading());
    try {
      final status = await _repository.placement();
      if (!isClosed) emit(PlacementLoaded(status));
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(PlacementError(f.message));
    }
  }

  /// True once per home screen when onboarding should open on its own.
  bool takeOnboardingTurn() {
    final s = state;
    if (_onboardingShown || s is! PlacementLoaded || !s.status.needsOnboarding) return false;
    _onboardingShown = true;
    return true;
  }
}
