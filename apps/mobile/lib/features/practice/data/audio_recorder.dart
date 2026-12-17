import 'dart:io';

import 'package:record/record.dart';

/// Microphone recording as a 16 kHz mono WAV file (what the API accepts).
abstract interface class AudioRecorderPort {
  Future<bool> hasPermission();
  Future<void> start();

  /// Path of the finished recording, or `null` when nothing was recorded.
  Future<String?> stop();
  Future<void> cancel();
  Future<void> dispose();
}

class RecordAudioRecorder implements AudioRecorderPort {
  RecordAudioRecorder() : _recorder = AudioRecorder();

  final AudioRecorder _recorder;

  @override
  Future<bool> hasPermission() => _recorder.hasPermission();

  @override
  Future<void> start() async {
    final path = '${Directory.systemTemp.path}/tt_${DateTime.now().microsecondsSinceEpoch}.wav';
    await _recorder.start(const RecordConfig(encoder: AudioEncoder.wav, sampleRate: 16000, numChannels: 1), path: path);
  }

  @override
  Future<String?> stop() => _recorder.stop();

  @override
  Future<void> cancel() => _recorder.cancel();

  @override
  Future<void> dispose() => _recorder.dispose();
}
