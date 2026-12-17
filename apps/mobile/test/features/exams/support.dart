import '../practice/support.dart';

export '../practice/support.dart' show FakeRecorder;

const examSetsJson =
    '[{"id":"s1","scope":"organization","category":"Umum","title":"Ujian Harian","active":true,"item_count":3,'
    '"created_at":"2026-12-17T00:00:00Z"},'
    '{"id":"p1","scope":"global","category":"Placement","title":"Pre-test","active":true,"item_count":2,'
    '"created_at":"2026-12-17T00:00:00Z"}]';

String answerJson(int position, {String outcome = 'unanswered', String? attempt}) {
  const sentences = ['I think so.', 'Thank you very much for your help today.', 'See you tomorrow.'];
  return '{"position":$position,"sentence":"${sentences[(position - 1) % 3]}","ipa":"aɪ θɪŋk soʊ",'
      '"outcome":"$outcome","attempt":${attempt ?? 'null'}}';
}

String sessionJson({
  String id = 'x1',
  String status = 'in_progress',
  String purpose = 'exam',
  List<String>? answers,
  String? result,
  double? score,
  String? level,
  int answered = 0,
}) {
  final list = answers ?? [answerJson(1), answerJson(2), answerJson(3)];
  return '{"id":"$id","exam_set_id":"s1","purpose":"$purpose","title":"Ujian Harian","category":"Umum",'
      '"status":"$status","item_count":${list.length},"answered_count":$answered,"score":${score ?? 'null'},'
      '"level":${level == null ? 'null' : '"$level"'},"started_at":"2026-12-17T08:00:00Z","finished_at":null,'
      '"completed_at":null,"answers":[${list.join(',')}],"result":${result ?? 'null'}}';
}

/// A completed session: one scored answer, one skipped, one failed; weak θ.
String completedJson({String purpose = 'exam', String? level}) => sessionJson(
  status: 'completed',
  purpose: purpose,
  score: 37.5,
  level: level,
  answered: 2,
  answers: [
    answerJson(
      1,
      outcome: 'scored',
      attempt: attemptJson(status: 'done', scored: true),
    ),
    answerJson(2),
    answerJson(
      3,
      outcome: 'failed',
      attempt: attemptJson(status: 'failed', errorCode: 'audio_invalid'),
    ),
  ],
  result:
      '{"score":37.5,"level":${level == null ? 'null' : '"$level"'},"scored":1,"skipped":1,"failed":1,'
      '"weak_phonemes":[{"phoneme":"θ","errors":2,"occurrences":3,"error_rate":0.67},'
      '{"phoneme":"ŋ","errors":1,"occurrences":2,"error_rate":0.5}]}',
);

String placementJson({String status = 'none', bool available = true, String? level, double? score, String? pending}) =>
    '{"status":"$status","available":$available,"level":${level == null ? 'null' : '"$level"'},'
    '"score":${score ?? 'null'},"taken_at":null,"session_id":null,'
    '"pending_session_id":${pending == null ? 'null' : '"$pending"'}}';

String historyJson({String? next}) =>
    '{"items":[{"id":"x2","exam_set_id":"p1","purpose":"placement","title":"Pre-test","category":"Placement",'
    '"status":"completed","item_count":2,"answered_count":2,"score":72.0,"level":"intermediate",'
    '"started_at":"2026-12-17T08:00:00Z","finished_at":null,"completed_at":null},'
    '{"id":"x1","exam_set_id":"s1","purpose":"exam","title":"Ujian Harian","category":"Umum",'
    '"status":"in_progress","item_count":3,"answered_count":1,"score":null,"level":null,'
    '"started_at":"2026-12-16T08:00:00Z","finished_at":null,"completed_at":null}],'
    '"next_cursor":${next == null ? 'null' : '"$next"'}}';
