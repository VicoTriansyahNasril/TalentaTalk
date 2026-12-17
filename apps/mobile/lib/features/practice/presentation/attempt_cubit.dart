import 'dart:async';
import 'dart:io';

import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/realtime/events.dart';
import '../../../core/realtime/realtime_client.dart';
import '../data/audio_recorder.dart';
import '../data/models.dart';
import '../data/practice_repository.dart';

sealed class AttemptState extends Equatable {
  const AttemptState();
  @override
  List<Object?> get props => [];
}

final class AttemptIdle extends AttemptState {
  const AttemptIdle();
}

final class AttemptRecording extends AttemptState {
  const AttemptRecording(this.elapsed);
  final Duration elapsed;
  @override
  List<Object?> get props => [elapsed];
}

final class AttemptUploading extends AttemptState {
  const AttemptUploading();
}

final class AttemptScoring extends AttemptState {
  const AttemptScoring();
}

final class AttemptScored extends AttemptState {
  const AttemptScored(this.attempt);
  final Attempt attempt;
  @override
  List<Object?> get props => [attempt];
}

final class AttemptFailed extends AttemptState {
  const AttemptFailed(this.message);
  final String message;
  @override
  List<Object?> get props => [message];
}

/// Record → upload → poll until scored, for one practice item.
class AttemptCubit extends Cubit<AttemptState> {
  AttemptCubit({
    required this._repository,
    required this._recorder,
    required this.itemId,
    this.maxDuration = const Duration(seconds: 15),
    this.tick = const Duration(seconds: 1),
    this.pollInterval = const Duration(seconds: 1),
    this.maxPolls = 60,
    this.events,
  }) : super(const AttemptIdle());

  static const permissionDenied = 'Izin mikrofon dibutuhkan untuk merekam. Aktifkan di pengaturan perangkat.';
  static const scoringTimeout = 'Penilaian belum selesai. Coba lagi beberapa saat lagi.';

  final PracticeRepository _repository;
  final AudioRecorderPort _recorder;
  final String itemId;
  final Duration maxDuration;
  final Duration tick;
  final Duration pollInterval;
  final int maxPolls;

  /// Realtime hints: a matching `attempt.updated` ends the current poll wait early.
  final Stream<RealtimeEvent>? events;

  Timer? _timer;
  final _stopwatch = Stopwatch();

  Future<void> startRecording() async {
    if (state is AttemptRecording || state is AttemptUploading || state is AttemptScoring) return;
    try {
      if (!await _recorder.hasPermission()) {
        emit(const AttemptFailed(permissionDenied));
        return;
      }
      await _recorder.start();
    } on Exception {
      emit(const AttemptFailed('Perekam tidak dapat dimulai.'));
      return;
    }
    _stopwatch
      ..reset()
      ..start();
    emit(const AttemptRecording(Duration.zero));
    _timer = Timer.periodic(tick, (_) {
      if (isClosed) return;
      final elapsed = _stopwatch.elapsed;
      if (elapsed >= maxDuration) {
        stopRecording();
      } else {
        emit(AttemptRecording(elapsed));
      }
    });
  }

  /// Stops recording, uploads the clip and polls for the score.
  Future<void> stopRecording() async {
    if (state is! AttemptRecording) return;
    _timer?.cancel();
    _stopwatch.stop();
    emit(const AttemptUploading());
    final path = await _recorder.stop();
    if (path == null) {
      emit(const AttemptFailed('Tidak ada rekaman. Coba lagi.'));
      return;
    }
    final Attempt submitted;
    try {
      submitted = await _repository.submit(itemId, path);
    } on PracticeFailure catch (f) {
      if (!isClosed) emit(AttemptFailed(f.message));
      return;
    } finally {
      _deleteQuietly(path);
    }
    if (isClosed) return;
    emit(const AttemptScoring());
    await _poll(submitted.id);
  }

  Future<void> _poll(String id) async {
    final signal = EventSignal(events, (e) => (e is AttemptUpdated && e.attemptId == id) || e is RealtimeReady);
    try {
      await _pollLoop(id, signal);
    } finally {
      await signal.cancel();
    }
  }

  Future<void> _pollLoop(String id, EventSignal signal) async {
    for (var i = 0; i < maxPolls; i++) {
      await signal.wait(pollInterval);
      if (isClosed) return;
      try {
        final attempt = await _repository.attempt(id);
        if (isClosed) return;
        if (attempt.status == AttemptStatus.done) return emit(AttemptScored(attempt));
        if (attempt.status == AttemptStatus.failed) return emit(AttemptFailed(attempt.errorMessage));
      } on PracticeNetworkFailure {
        // Keep polling through short network blips.
      } on PracticeFailure catch (f) {
        return emit(AttemptFailed(f.message));
      }
    }
    if (!isClosed) emit(const AttemptFailed(scoringTimeout));
  }

  void reset() {
    if (state is AttemptScored || state is AttemptFailed) emit(const AttemptIdle());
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
    if (state is AttemptRecording) await _recorder.cancel();
    await _recorder.dispose();
    return super.close();
  }
}
