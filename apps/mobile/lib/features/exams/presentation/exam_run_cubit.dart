import 'dart:async';
import 'dart:io';

import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../practice/data/audio_recorder.dart';
import '../../practice/data/models.dart';
import '../data/exam_repository.dart';
import '../data/models.dart';

enum ExamPhase { loading, idle, recording, uploading, finishing, finished, error }

class ExamRunState extends Equatable {
  const ExamRunState({
    this.session,
    this.index = 0,
    this.phase = ExamPhase.loading,
    this.elapsed = Duration.zero,
    this.answered = const {},
    this.message,
  });

  final ExamSession? session;

  /// Index into `session.answers` of the sentence on screen.
  final int index;
  final ExamPhase phase;
  final Duration elapsed;

  /// Positions with a recording.
  final Set<int> answered;

  /// Feedback for the last action (saved, upload error…).
  final String? message;

  ExamAnswer? get current => session?.answers.elementAtOrNull(index);
  int get total => session?.answers.length ?? 0;
  int get unansweredCount => total - answered.length;
  bool get isLast => index >= total - 1;
  bool get busy => phase == ExamPhase.recording || phase == ExamPhase.uploading || phase == ExamPhase.finishing;
  bool get currentAnswered => current != null && answered.contains(current!.position);

  ExamRunState copyWith({
    ExamSession? session,
    int? index,
    ExamPhase? phase,
    Duration? elapsed,
    Set<int>? answered,
    String? message,
    bool clearMessage = false,
  }) => ExamRunState(
    session: session ?? this.session,
    index: index ?? this.index,
    phase: phase ?? this.phase,
    elapsed: elapsed ?? this.elapsed,
    answered: answered ?? this.answered,
    message: clearMessage ? null : (message ?? this.message),
  );

  @override
  List<Object?> get props => [session, index, phase, elapsed, answered, message];
}

/// One exam session: record each sentence (upload, no waiting for the score), then finish.
class ExamRunCubit extends Cubit<ExamRunState> {
  ExamRunCubit({
    required this._repository,
    required this._recorder,
    required this.sessionId,
    this.maxDuration = const Duration(seconds: 15),
    this.tick = const Duration(seconds: 1),
  }) : super(const ExamRunState());

  static const saved = 'Jawaban tersimpan.';
  static const permissionDenied = 'Izin mikrofon dibutuhkan untuk merekam. Aktifkan di pengaturan perangkat.';

  final ExamRepository _repository;
  final AudioRecorderPort _recorder;
  final String sessionId;
  final Duration maxDuration;
  final Duration tick;

  Timer? _timer;
  final _stopwatch = Stopwatch();

  Future<void> load() async {
    emit(const ExamRunState());
    try {
      final session = await _repository.session(sessionId);
      if (isClosed) return;
      final answered = {
        for (final a in session.answers)
          if (a.answered) a.position,
      };
      final firstOpen = session.answers.indexWhere((a) => !a.answered);
      emit(
        ExamRunState(
          session: session,
          index: firstOpen < 0 ? 0 : firstOpen,
          phase: session.status == SessionStatus.inProgress ? ExamPhase.idle : ExamPhase.finished,
          answered: answered,
        ),
      );
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(ExamRunState(phase: ExamPhase.error, message: f.message));
    }
  }

  void goTo(int index) {
    if (state.busy || state.session == null || index < 0 || index >= state.total) return;
    emit(state.copyWith(index: index, clearMessage: true));
  }

  void next() => goTo(state.index + 1);
  void previous() => goTo(state.index - 1);

  Future<void> startRecording() async {
    if (state.phase != ExamPhase.idle || state.current == null) return;
    try {
      if (!await _recorder.hasPermission()) {
        emit(state.copyWith(message: permissionDenied));
        return;
      }
      await _recorder.start();
    } on Exception {
      emit(state.copyWith(message: 'Perekam tidak dapat dimulai.'));
      return;
    }
    _stopwatch
      ..reset()
      ..start();
    emit(state.copyWith(phase: ExamPhase.recording, elapsed: Duration.zero, clearMessage: true));
    _timer = Timer.periodic(tick, (_) {
      if (isClosed) return;
      final elapsed = _stopwatch.elapsed;
      if (elapsed >= maxDuration) {
        stopRecording();
      } else {
        emit(state.copyWith(elapsed: elapsed));
      }
    });
  }

  /// Stops, uploads the answer and moves to the next unanswered sentence.
  Future<void> stopRecording() async {
    if (state.phase != ExamPhase.recording) return;
    _timer?.cancel();
    _stopwatch.stop();
    final position = state.current!.position;
    emit(state.copyWith(phase: ExamPhase.uploading));
    final path = await _recorder.stop();
    if (path == null) {
      emit(state.copyWith(phase: ExamPhase.idle, message: 'Tidak ada rekaman. Coba lagi.'));
      return;
    }
    try {
      await _repository.answer(sessionId, position, path);
    } on SessionClosed catch (f) {
      if (!isClosed) emit(state.copyWith(phase: ExamPhase.finished, message: f.message));
      return;
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(state.copyWith(phase: ExamPhase.idle, message: f.message));
      return;
    } finally {
      _deleteQuietly(path);
    }
    if (isClosed) return;
    final answered = {...state.answered, position};
    final answers = state.session!.answers;
    // Next unanswered after the current one, else the first unanswered, else stay.
    var next = answers.indexWhere((a) => !answered.contains(a.position), state.index + 1);
    if (next < 0) next = answers.indexWhere((a) => !answered.contains(a.position));
    emit(
      state.copyWith(phase: ExamPhase.idle, answered: answered, index: next < 0 ? state.index : next, message: saved),
    );
  }

  Future<void> finish() async {
    if (state.phase != ExamPhase.idle) return;
    emit(state.copyWith(phase: ExamPhase.finishing, clearMessage: true));
    try {
      final session = await _repository.finish(sessionId);
      if (!isClosed) emit(state.copyWith(session: session, phase: ExamPhase.finished));
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(state.copyWith(phase: ExamPhase.idle, message: f.message));
    }
  }

  void _deleteQuietly(String path) {
    try {
      final file = File(path);
      if (file.existsSync()) file.deleteSync();
    } on FileSystemException {
      // Temp files are cleaned by the OS eventually.
    }
  }

  @override
  Future<void> close() async {
    _timer?.cancel();
    if (state.phase == ExamPhase.recording) await _recorder.cancel();
    await _recorder.dispose();
    return super.close();
  }
}
