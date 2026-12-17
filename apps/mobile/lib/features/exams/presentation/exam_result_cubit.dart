import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/realtime/events.dart';
import '../../../core/realtime/realtime_client.dart';
import '../../practice/data/models.dart';
import '../data/exam_repository.dart';
import '../data/models.dart';

sealed class ExamResultState extends Equatable {
  const ExamResultState();
  @override
  List<Object?> get props => [];
}

final class ResultLoading extends ExamResultState {
  const ResultLoading();
}

/// Finished, answers still being scored.
final class ResultWaiting extends ExamResultState {
  const ResultWaiting(this.session);
  final ExamSession session;
  @override
  List<Object?> get props => [session];
}

final class ResultReady extends ExamResultState {
  const ResultReady(this.session);
  final ExamSession session;
  @override
  List<Object?> get props => [session];
}

final class ResultError extends ExamResultState {
  const ResultError(this.message);
  final String message;
  @override
  List<Object?> get props => [message];
}

/// Loads a session and polls it until it is completed.
class ExamResultCubit extends Cubit<ExamResultState> {
  ExamResultCubit({
    required this._repository,
    required this.sessionId,
    this.pollInterval = const Duration(seconds: 2),
    this.maxPolls = 90,
    this.events,
  }) : super(const ResultLoading());

  static const timeout = 'Penilaian belum selesai. Buka riwayat beberapa saat lagi untuk melihat hasilnya.';

  final ExamRepository _repository;
  final String sessionId;
  final Duration pollInterval;
  final int maxPolls;

  /// Realtime hints: `exam_session.completed` for this session ends the current wait early.
  final Stream<RealtimeEvent>? events;

  Future<void> load() async {
    emit(const ResultLoading());
    final signal = EventSignal(
      events,
      (e) => (e is ExamSessionCompleted && e.sessionId == sessionId) || e is RealtimeReady,
    );
    try {
      await _load(signal);
    } finally {
      await signal.cancel();
    }
  }

  Future<void> _load(EventSignal signal) async {
    for (var i = 0; i <= maxPolls; i++) {
      if (i > 0) await signal.wait(pollInterval);
      if (isClosed) return;
      try {
        final session = await _repository.session(sessionId);
        if (isClosed) return;
        if (session.status == SessionStatus.completed) return emit(ResultReady(session));
        emit(ResultWaiting(session));
      } on PracticeNetworkFailure {
        if (state is ResultLoading && i == maxPolls) break;
        // Keep polling through short network blips.
      } on PracticeFailure catch (f) {
        return emit(ResultError(f.message));
      }
    }
    if (!isClosed) emit(const ResultError(timeout));
  }
}
