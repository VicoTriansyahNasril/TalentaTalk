export '../practice/support.dart' show FakeRecorder;

const topicsJson =
    '[{"id":"tp1","scope":"global","title":"Remote work","description":"Working from home","level":"beginner",'
    '"created_at":"2026-12-17T00:00:00Z"},'
    '{"id":"tp2","scope":"organization","title":"Code review","description":null,"level":"intermediate",'
    '"created_at":"2026-12-17T00:00:00Z"}]';

String turnJson({
  String id = 't1',
  int seq = 1,
  String role = 'assistant',
  String? input,
  String status = 'done',
  String text = "Hi! Let's practise talking about Remote work.",
  String? replyTo,
  double? wpm,
  String issues = 'null',
  String? feedback,
  String? model = 'template-v1',
  String? error,
}) =>
    '{"id":"$id","seq":$seq,"role":"$role","input":${input == null ? null : '"$input"'},"status":"$status",'
    '"text":"$text","reply_to":${replyTo == null ? null : '"$replyTo"'},"wpm":${wpm ?? 'null'},'
    '"speech_seconds":null,"duration_ms":null,"grammar_issues":$issues,'
    '"feedback":${feedback == null ? null : '"$feedback"'},"model_version":${model == null ? null : '"$model"'},'
    '"error_code":${error == null ? null : '"$error"'},"created_at":"2026-12-17T08:00:00Z"}';

const issueJson = '[{"excerpt":"i","message":"Kata ganti I selalu kapital","suggestion":"I"}]';

/// User turn t2 answered by t3.
String userTurnJson({String status = 'done', String text = 'i like it.', String? input = 'text', double? wpm}) =>
    turnJson(
      id: 't2',
      seq: 2,
      role: 'user',
      input: input,
      status: status,
      text: text,
      wpm: wpm,
      issues: status == 'done' ? issueJson : 'null',
      feedback: status == 'done' ? 'Ada 1 hal yang bisa diperbaiki.' : null,
      model: status == 'done' ? 'fake-llm-v1/conv-v1' : null,
    );

String replyTurnJson() => turnJson(
  id: 't3',
  seq: 3,
  text: 'Thanks for sharing. What do you find most interesting about Remote work?',
  replyTo: 't2',
  model: 'fake-llm-v1/conv-v1',
);

const reportJson =
    '{"avg_wpm":118.4,"user_turns":2,"spoken_turns":1,"grammar_issue_count":1,'
    '"grammar_issues":[{"excerpt":"i","message":"Kata ganti I selalu kapital","suggestion":"I"}],'
    '"feedback":{"comment":"Sesi latihan selesai.","strengths":["Menyelesaikan 2 giliran bicara"],'
    '"improvements":["Berikan jawaban yang lebih panjang"],"model_version":"fake-llm-v1/conv-v1"}}';

String conversationJson({
  String id = 'c1',
  String kind = 'conversation',
  String status = 'active',
  List<String>? turns,
  String report = 'null',
  String questions = '[]',
}) {
  final list = turns ?? [turnJson()];
  return '{"id":"$id","kind":"$kind","topic_id":"tp1","title":"${kind == 'interview' ? 'Simulasi wawancara' : 'Remote work'}",'
      '"level":"beginner","status":"$status","user_turns":${list.where((t) => t.contains('"role":"user"')).length},'
      '"avg_wpm":null,"started_at":"2026-12-17T08:00:00Z","ended_at":null,"completed_at":null,'
      '"context":"Remote work - Working from home","questions":$questions,"turns":[${list.join(',')}],'
      '"report":$report}';
}

String conversationHistoryJson() =>
    '{"items":[{"id":"c1","kind":"conversation","topic_id":"tp1","title":"Remote work","level":"beginner",'
    '"status":"completed","user_turns":2,"avg_wpm":118.4,"started_at":"2026-12-17T08:00:00Z","ended_at":null,'
    '"completed_at":null}],"next_cursor":null}';
