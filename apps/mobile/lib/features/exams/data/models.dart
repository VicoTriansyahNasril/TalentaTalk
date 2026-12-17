import 'package:equatable/equatable.dart';

import '../../practice/data/models.dart';

/// Exam set categories reserved for the placement pre-test (hidden from the exam list).
const placementCategories = {'placement', 'pre-test', 'pretest'};

bool isPlacementCategory(String category) => placementCategories.contains(category.trim().toLowerCase());

enum Level {
  beginner('Pemula'),
  intermediate('Menengah'),
  advanced('Mahir');

  const Level(this.label);
  final String label;

  static Level? parse(String? value) => values.where((l) => l.name == value).firstOrNull;
}

enum ExamPurpose {
  exam('Ujian'),
  placement('Pre-test');

  const ExamPurpose(this.label);
  final String label;

  static ExamPurpose parse(String value) => value == 'placement' ? placement : exam;
}

enum SessionStatus {
  inProgress,
  scoring,
  completed;

  static SessionStatus parse(String value) => switch (value) {
    'in_progress' => inProgress,
    'scoring' => scoring,
    _ => completed,
  };
}

enum AnswerOutcome {
  unanswered,
  pending,
  scored,
  failed;

  static AnswerOutcome parse(String value) => values.firstWhere((o) => o.name == value, orElse: () => unanswered);
}

/// `ExamSet` from `/v1/catalog/exam-sets`.
class ExamSetSummary extends Equatable {
  const ExamSetSummary({required this.id, required this.title, required this.category, required this.itemCount});

  factory ExamSetSummary.fromJson(Map<String, dynamic> json) => ExamSetSummary(
    id: json['id'] as String,
    title: json['title'] as String,
    category: json['category'] as String,
    itemCount: (json['item_count'] as num).toInt(),
  );

  final String id;
  final String title;
  final String category;
  final int itemCount;

  @override
  List<Object?> get props => [id, title, category, itemCount];
}

class ExamAnswer extends Equatable {
  const ExamAnswer({
    required this.position,
    required this.sentence,
    required this.ipa,
    required this.outcome,
    this.attempt,
  });

  factory ExamAnswer.fromJson(Map<String, dynamic> json) => ExamAnswer(
    position: (json['position'] as num).toInt(),
    sentence: json['sentence'] as String,
    ipa: json['ipa'] as String,
    outcome: AnswerOutcome.parse(json['outcome'] as String),
    attempt: json['attempt'] == null ? null : Attempt.fromJson(json['attempt'] as Map<String, dynamic>),
  );

  final int position;
  final String sentence;
  final String ipa;
  final AnswerOutcome outcome;
  final Attempt? attempt;

  bool get answered => outcome != AnswerOutcome.unanswered;

  @override
  List<Object?> get props => [position, sentence, ipa, outcome, attempt];
}

class WeakPhoneme extends Equatable {
  const WeakPhoneme({required this.phoneme, required this.errors, required this.occurrences});

  factory WeakPhoneme.fromJson(Map<String, dynamic> json) => WeakPhoneme(
    phoneme: json['phoneme'] as String,
    errors: (json['errors'] as num).toInt(),
    occurrences: (json['occurrences'] as num).toInt(),
  );

  final String phoneme;
  final int errors;
  final int occurrences;

  @override
  List<Object?> get props => [phoneme, errors, occurrences];
}

class ExamResult extends Equatable {
  const ExamResult({
    this.score,
    this.level,
    required this.scored,
    required this.skipped,
    required this.failed,
    required this.weakPhonemes,
  });

  factory ExamResult.fromJson(Map<String, dynamic> json) => ExamResult(
    score: (json['score'] as num?)?.toDouble(),
    level: Level.parse(json['level'] as String?),
    scored: (json['scored'] as num).toInt(),
    skipped: (json['skipped'] as num).toInt(),
    failed: (json['failed'] as num).toInt(),
    weakPhonemes: [
      for (final w in json['weak_phonemes'] as List<dynamic>) WeakPhoneme.fromJson(w as Map<String, dynamic>),
    ],
  );

  final double? score;
  final Level? level;
  final int scored;
  final int skipped;
  final int failed;
  final List<WeakPhoneme> weakPhonemes;

  @override
  List<Object?> get props => [score, level, scored, skipped, failed, weakPhonemes];
}

/// `ExamSessionSummary` (history rows) and the head of `ExamSession`.
class ExamSessionSummary extends Equatable {
  const ExamSessionSummary({
    required this.id,
    required this.purpose,
    required this.title,
    required this.category,
    required this.status,
    required this.itemCount,
    required this.answeredCount,
    required this.startedAt,
    this.score,
    this.level,
  });

  factory ExamSessionSummary.fromJson(Map<String, dynamic> json) => ExamSessionSummary(
    id: json['id'] as String,
    purpose: ExamPurpose.parse(json['purpose'] as String),
    title: json['title'] as String,
    category: json['category'] as String,
    status: SessionStatus.parse(json['status'] as String),
    itemCount: (json['item_count'] as num).toInt(),
    answeredCount: (json['answered_count'] as num).toInt(),
    startedAt: DateTime.parse(json['started_at'] as String),
    score: (json['score'] as num?)?.toDouble(),
    level: Level.parse(json['level'] as String?),
  );

  final String id;
  final ExamPurpose purpose;
  final String title;
  final String category;
  final SessionStatus status;
  final int itemCount;
  final int answeredCount;
  final DateTime startedAt;
  final double? score;
  final Level? level;

  @override
  List<Object?> get props => [id, purpose, title, category, status, itemCount, answeredCount, startedAt, score, level];
}

class ExamSession extends Equatable {
  const ExamSession({required this.summary, required this.answers, this.result});

  factory ExamSession.fromJson(Map<String, dynamic> json) => ExamSession(
    summary: ExamSessionSummary.fromJson(json),
    answers: [for (final a in json['answers'] as List<dynamic>) ExamAnswer.fromJson(a as Map<String, dynamic>)],
    result: json['result'] == null ? null : ExamResult.fromJson(json['result'] as Map<String, dynamic>),
  );

  final ExamSessionSummary summary;
  final List<ExamAnswer> answers;
  final ExamResult? result;

  String get id => summary.id;
  SessionStatus get status => summary.status;

  /// Scored by the development placeholder (no real speech recognition).
  bool get hasPlaceholderScores => answers.any((a) => a.attempt?.isPlaceholderScore ?? false);

  @override
  List<Object?> get props => [summary, answers, result];
}

class SessionPage {
  const SessionPage(this.items, this.nextCursor);
  final List<ExamSessionSummary> items;
  final String? nextCursor;
}

enum PlacementState { none, completed, skipped }

/// `PlacementStatus` from `/v1/placement`.
class PlacementStatus extends Equatable {
  const PlacementStatus({
    required this.state,
    required this.available,
    this.level,
    this.score,
    this.sessionId,
    this.pendingSessionId,
  });

  factory PlacementStatus.fromJson(Map<String, dynamic> json) => PlacementStatus(
    state: PlacementState.values.firstWhere((s) => s.name == json['status'], orElse: () => PlacementState.none),
    available: json['available'] as bool,
    level: Level.parse(json['level'] as String?),
    score: (json['score'] as num?)?.toDouble(),
    sessionId: json['session_id'] as String?,
    pendingSessionId: json['pending_session_id'] as String?,
  );

  final PlacementState state;
  final bool available;
  final Level? level;
  final double? score;
  final String? sessionId;
  final String? pendingSessionId;

  /// Show onboarding on its own: nothing taken or skipped, nothing running, a pre-test exists.
  bool get needsOnboarding => state == PlacementState.none && available && pendingSessionId == null;

  @override
  List<Object?> get props => [state, available, level, score, sessionId, pendingSessionId];
}
