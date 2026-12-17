import 'dart:io';

import 'package:talentatalk_mobile/features/practice/data/audio_recorder.dart';

const categoriesJson =
    '[{"kind":"word","category":"θ","item_count":2},{"kind":"word","category":"i-ɪ","item_count":1}]';

const itemJson =
    '{"id":"i1","scope":"global","kind":"word","category":"θ","text":"think","ipa":"/θɪŋk/","meaning":"berpikir",'
    '"definition":null,"difficulty":"easy","created_at":"2026-12-17T00:00:00Z","updated_at":"2026-12-17T00:00:00Z"}';

String attemptJson({String status = 'queued', String? errorCode, bool scored = false}) =>
    '{"id":"a1","item_id":"i1","kind":"word","target_text":"think","target_ipa":"/θɪŋk/","status":"$status",'
    '"score":${scored ? 75.0 : null},"spoken_ipa":${scored ? '"s ɪ ŋ k"' : null},'
    '"phonemes":${scored ? '[{"expected":"θ","spoken":"s","status":"substituted"},{"expected":"ɪ","spoken":"ɪ","status":"correct"},'
              '{"expected":"ŋ","spoken":"","status":"missing"},{"expected":"","spoken":"ə","status":"extra"}]' : null},'
    '"model_version":${scored ? '"heuristic-energy-v1"' : null},"error_code":${errorCode == null ? null : '"$errorCode"'},'
    '"duration_ms":900,"created_at":"2026-12-17T00:00:00Z","scored_at":null}';

/// Recorder double that "records" by writing a small temp file.
class FakeRecorder implements AudioRecorderPort {
  FakeRecorder({this.permission = true});
  final bool permission;
  int starts = 0;
  bool cancelled = false;
  bool disposed = false;
  String? lastPath;

  @override
  Future<bool> hasPermission() async => permission;

  @override
  Future<void> start() async => starts++;

  @override
  Future<String?> stop() async {
    final file = File('${Directory.systemTemp.path}/tt_test_${DateTime.now().microsecondsSinceEpoch}.wav');
    file.writeAsBytesSync(List.filled(64, 1));
    return lastPath = file.path;
  }

  @override
  Future<void> cancel() async => cancelled = true;

  @override
  Future<void> dispose() async => disposed = true;
}
