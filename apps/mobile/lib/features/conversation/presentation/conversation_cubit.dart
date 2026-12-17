import 'dart:async';
import 'dart:io';

import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/realtime/events.dart';
import '../../practice/data/audio_recorder.dart';
import '../../practice/data/models.dart';
import '../data/conversation_repository.dart';
import '../data/models.dart';

enum ChatPhase { loading, ready, recording, sending, ending, error }

class ConversationState extends Equatable {
  const ConversationState({
    this.session,
    this.phase = ChatPhase.loading,
    this.elapsed = Duration.zero,
    this.streaming,
    this.message,
  });

  final ConversationSession? session;
  final ChatPhase phase;

  /// Recording time of the current answer.
  final Duration elapsed;

  /// Assistant reply text received so far (while a reply streams in).
  final String? streaming;

  /// Feedback for the last action (send error, failed turn…).
  final String? message;

  bool get active => session?.status == ConversationStatus.active;
  bool get waitingForReply => session?.pendingReply ?? false;
  bool get canSend => active && phase == ChatPhase.ready && !waitingForReply;

  ConversationState copyWith({
    ConversationSession? session,
    ChatPhase? phase,
    Duration? elapsed,
    String? streaming,
    bool clearStreaming = false,
    String? message,
    bool clearMessage = false,
  }) => ConversationState(
    session: session ?? this.session,
    phase: phase ?? this.phase,
    elapsed: elapsed ?? this.elapsed,
    streaming: clearStreaming ? null : (streaming ?? this.streaming),
    message: clearMessage ? null : (message ?? this.message),
  );

  @override
  List<Object?> get props => [session, phase, elapsed, streaming, message];
}

/// One conversation or interview: send typed or recorded turns, show the reply as it streams in
/// (realtime events), end the session and wait for its summary. Polls while something is pending,
/// in case realtime events are missed.
class ConversationCubit extends Cubit<ConversationState> {
  ConversationCubit({
    required this._repository,
    required this.sessionId,
    this._recorder,
    Stream<RealtimeEvent>? events,
    this.pollInterval = const Duration(seconds: 3),
    this.maxDuration = const Duration(seconds: 60),
    this.tick = const Duration(seconds: 1),
  }) : super(const ConversationState()) {
    _events = events?.listen(_onEvent);
  }

  static const permissionDenied = 'Izin mikrofon dibutuhkan untuk merekam. Aktifkan di pengaturan perangkat.';

  final ConversationRepository _repository;
  final AudioRecorderPort? _recorder;
  final String sessionId;
  final Duration pollInterval;
  final Duration maxDuration;
  final Duration tick;

  StreamSubscription<RealtimeEvent>? _events;
  Timer? _poll;
  Timer? _timer;
  final _stopwatch = Stopwatch();
  bool _refreshing = false;

  Future<void> load() async {
    emit(state.copyWith(phase: ChatPhase.loading, clearMessage: true));
    try {
      final session = await _repository.session(sessionId);
      if (isClosed) return;
      emit(state.copyWith(session: session, phase: ChatPhase.ready));
      _poll ??= Timer.periodic(pollInterval, (_) => _pollTick());
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(state.copyWith(phase: ChatPhase.error, message: f.message));
    }
  }

  void _pollTick() {
    final s = state.session;
    if (s == null || state.phase != ChatPhase.ready) return;
    if (s.pendingReply || s.status == ConversationStatus.summarizing) refresh();
  }

  /// Re-reads the session (after reconnecting, on completion, or as the polling fallback).
  Future<void> refresh() async {
    if (_refreshing || isClosed) return;
    _refreshing = true;
    try {
      final session = await _repository.session(sessionId);
      if (isClosed) return;
      emit(state.copyWith(session: session, clearStreaming: !session.pendingReply));
    } on PracticeFailure {
      // Keep the current view; the next poll or event tries again.
    } finally {
      _refreshing = false;
    }
  }

  void _onEvent(RealtimeEvent event) {
    if (isClosed) return;
    final session = state.session;
    switch (event) {
      case RealtimeReady():
        if (session != null) refresh();
      case ConversationTranscript(sessionId: final id, :final turn) when id == sessionId && session != null:
        emit(state.copyWith(session: session.withTurn(ConversationTurn.fromJson(turn))));
      case ConversationDelta(sessionId: final id, :final delta) when id == sessionId:
        emit(state.copyWith(streaming: (state.streaming ?? '') + delta));
      case ConversationReset(sessionId: final id) when id == sessionId:
        emit(state.copyWith(streaming: ''));
      case ConversationReplied(sessionId: final id, :final userTurn, :final assistantTurn)
          when id == sessionId && session != null:
        emit(
          state.copyWith(
            session: session
                .withTurn(ConversationTurn.fromJson(userTurn))
                .withTurn(ConversationTurn.fromJson(assistantTurn)),
            clearStreaming: true,
          ),
        );
      case ConversationFailed(sessionId: final id, :final turn) when id == sessionId && session != null:
        final failed = ConversationTurn.fromJson(turn);
        emit(state.copyWith(session: session.withTurn(failed), clearStreaming: true, message: failed.errorMessage));
      case ConversationCompleted(sessionId: final id) when id == sessionId:
        refresh();
      default:
        break;
    }
  }

  Future<void> sendText(String text) async {
    final trimmed = text.trim();
    if (trimmed.isEmpty || !state.canSend) return;
    emit(state.copyWith(phase: ChatPhase.sending, clearMessage: true));
    await _send(() => _repository.sendText(sessionId, trimmed));
  }

  Future<void> _send(Future<ConversationTurn> Function() call) async {
    try {
      final turn = await call();
      if (isClosed) return;
      emit(state.copyWith(session: state.session!.withTurn(turn), phase: ChatPhase.ready, streaming: ''));
    } on ConflictFailure catch (f) {
      if (isClosed) return;
      emit(state.copyWith(phase: ChatPhase.ready, message: f.message));
      await refresh();
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(state.copyWith(phase: ChatPhase.ready, message: f.message));
    }
  }

  Future<void> startRecording() async {
    final recorder = _recorder;
    if (recorder == null || !state.canSend) return;
    try {
      if (!await recorder.hasPermission()) {
        emit(state.copyWith(message: permissionDenied));
        return;
      }
      await recorder.start();
    } on Exception {
      emit(state.copyWith(message: 'Perekam tidak dapat dimulai.'));
      return;
    }
    _stopwatch
      ..reset()
      ..start();
    emit(state.copyWith(phase: ChatPhase.recording, elapsed: Duration.zero, clearMessage: true));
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

  /// Stops and uploads the answer.
  Future<void> stopRecording() async {
    if (state.phase != ChatPhase.recording) return;
    _timer?.cancel();
    _stopwatch.stop();
    emit(state.copyWith(phase: ChatPhase.sending));
    final path = await _recorder!.stop();
    if (path == null) {
      emit(state.copyWith(phase: ChatPhase.ready, message: 'Tidak ada rekaman. Coba lagi.'));
      return;
    }
    try {
      await _send(() => _repository.sendAudio(sessionId, path));
    } finally {
      _deleteQuietly(path);
    }
  }

  /// Ends the session; the summary follows (status `summarizing` → `completed`).
  Future<bool> end() async {
    if (state.session == null || state.phase == ChatPhase.ending) return false;
    if (state.phase == ChatPhase.recording) {
      _timer?.cancel();
      await _recorder?.cancel();
    }
    emit(state.copyWith(phase: ChatPhase.ending, clearMessage: true));
    try {
      final session = await _repository.end(sessionId);
      if (isClosed) return false;
      emit(state.copyWith(session: session, phase: ChatPhase.ready));
      return true;
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(state.copyWith(phase: ChatPhase.ready, message: f.message));
      return false;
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
    _poll?.cancel();
    _timer?.cancel();
    await _events?.cancel();
    final recorder = _recorder;
    if (recorder != null) {
      if (state.phase == ChatPhase.recording) await recorder.cancel();
      await recorder.dispose();
    }
    return super.close();
  }
}
