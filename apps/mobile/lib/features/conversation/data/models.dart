import 'package:equatable/equatable.dart';

import '../../exams/data/models.dart' show Level;

enum ConversationKind {
  conversation('Percakapan'),
  interview('Wawancara');

  const ConversationKind(this.label);
  final String label;

  static ConversationKind parse(String value) => value == 'interview' ? interview : conversation;
}

enum ConversationStatus {
  active,
  summarizing,
  completed;

  static ConversationStatus parse(String value) => values.firstWhere((s) => s.name == value, orElse: () => active);
}

enum TurnRole { user, assistant }

enum TurnStatus {
  queued,
  processing,
  done,
  failed;

  static TurnStatus parse(String value) => values.firstWhere((s) => s.name == value, orElse: () => done);
}

/// Results of the deterministic placeholder providers (no real AI) are labelled "Mode uji".
bool isTestModel(String? modelVersion) =>
    modelVersion != null && RegExp(r'(^|[;/ ])(fake|heuristic|template)').hasMatch(modelVersion);

class ConversationTopic extends Equatable {
  const ConversationTopic({required this.id, required this.title, this.description, required this.level});

  factory ConversationTopic.fromJson(Map<String, dynamic> json) => ConversationTopic(
    id: json['id'] as String,
    title: json['title'] as String,
    description: json['description'] as String?,
    level: Level.parse(json['level'] as String?) ?? Level.beginner,
  );

  final String id;
  final String title;
  final String? description;
  final Level level;

  @override
  List<Object?> get props => [id, title, description, level];
}

class GrammarIssue extends Equatable {
  const GrammarIssue({required this.excerpt, required this.message, required this.suggestion});

  factory GrammarIssue.fromJson(Map<String, dynamic> json) => GrammarIssue(
    excerpt: json['excerpt'] as String? ?? '',
    message: json['message'] as String? ?? '',
    suggestion: json['suggestion'] as String? ?? '',
  );

  final String excerpt;
  final String message;
  final String suggestion;

  @override
  List<Object?> get props => [excerpt, message, suggestion];
}

List<GrammarIssue> _issues(Object? json) => [
  for (final i in (json as List<dynamic>? ?? const [])) GrammarIssue.fromJson(i as Map<String, dynamic>),
];

class ConversationTurn extends Equatable {
  const ConversationTurn({
    required this.id,
    required this.seq,
    required this.role,
    required this.status,
    required this.text,
    this.audio = false,
    this.replyTo,
    this.wpm,
    this.grammarIssues = const [],
    this.feedback,
    this.modelVersion,
    this.errorCode,
  });

  factory ConversationTurn.fromJson(Map<String, dynamic> json) => ConversationTurn(
    id: json['id'] as String,
    seq: (json['seq'] as num).toInt(),
    role: json['role'] == 'assistant' ? TurnRole.assistant : TurnRole.user,
    status: TurnStatus.parse(json['status'] as String),
    text: json['text'] as String? ?? '',
    audio: json['input'] == 'audio',
    replyTo: json['reply_to'] as String?,
    wpm: (json['wpm'] as num?)?.toDouble(),
    grammarIssues: _issues(json['grammar_issues']),
    feedback: json['feedback'] as String?,
    modelVersion: json['model_version'] as String?,
    errorCode: json['error_code'] as String?,
  );

  final String id;
  final int seq;
  final TurnRole role;
  final TurnStatus status;
  final String text;

  /// A recorded (spoken) user turn.
  final bool audio;
  final String? replyTo;
  final double? wpm;
  final List<GrammarIssue> grammarIssues;
  final String? feedback;
  final String? modelVersion;
  final String? errorCode;

  bool get isUser => role == TurnRole.user;
  bool get pending => status == TurnStatus.queued || status == TurnStatus.processing;

  String get errorMessage => switch (errorCode) {
    'no_speech' => 'Tidak ada suara yang terdengar. Coba rekam lagi lebih dekat ke mikrofon.',
    'audio_invalid' => 'Rekaman tidak dapat diproses. Coba rekam lagi.',
    'ai_unavailable' => 'Layanan AI sedang tidak tersedia. Coba lagi nanti.',
    _ => 'Balasan gagal dibuat. Kirim ulang jawaban Anda.',
  };

  @override
  List<Object?> get props => [id, seq, role, status, text, audio, replyTo, wpm, grammarIssues, feedback, errorCode];
}

class SessionFeedback extends Equatable {
  const SessionFeedback({
    required this.comment,
    this.strengths = const [],
    this.improvements = const [],
    this.modelVersion,
  });

  factory SessionFeedback.fromJson(Map<String, dynamic> json) => SessionFeedback(
    comment: json['comment'] as String? ?? '',
    strengths: [for (final s in json['strengths'] as List<dynamic>? ?? const []) s as String],
    improvements: [for (final s in json['improvements'] as List<dynamic>? ?? const []) s as String],
    modelVersion: json['model_version'] as String?,
  );

  final String comment;
  final List<String> strengths;
  final List<String> improvements;
  final String? modelVersion;

  @override
  List<Object?> get props => [comment, strengths, improvements, modelVersion];
}

class SessionReport extends Equatable {
  const SessionReport({
    this.avgWpm,
    required this.userTurns,
    required this.spokenTurns,
    required this.grammarIssueCount,
    this.grammarIssues = const [],
    this.feedback,
  });

  factory SessionReport.fromJson(Map<String, dynamic> json) => SessionReport(
    avgWpm: (json['avg_wpm'] as num?)?.toDouble(),
    userTurns: (json['user_turns'] as num).toInt(),
    spokenTurns: (json['spoken_turns'] as num).toInt(),
    grammarIssueCount: (json['grammar_issue_count'] as num).toInt(),
    grammarIssues: _issues(json['grammar_issues']),
    feedback: json['feedback'] == null ? null : SessionFeedback.fromJson(json['feedback'] as Map<String, dynamic>),
  );

  final double? avgWpm;
  final int userTurns;
  final int spokenTurns;
  final int grammarIssueCount;
  final List<GrammarIssue> grammarIssues;
  final SessionFeedback? feedback;

  @override
  List<Object?> get props => [avgWpm, userTurns, spokenTurns, grammarIssueCount, grammarIssues, feedback];
}

class ConversationSummary extends Equatable {
  const ConversationSummary({
    required this.id,
    required this.kind,
    required this.title,
    this.level,
    required this.status,
    required this.userTurns,
    this.avgWpm,
    required this.startedAt,
  });

  factory ConversationSummary.fromJson(Map<String, dynamic> json) => ConversationSummary(
    id: json['id'] as String,
    kind: ConversationKind.parse(json['kind'] as String),
    title: json['title'] as String,
    level: Level.parse(json['level'] as String?),
    status: ConversationStatus.parse(json['status'] as String),
    userTurns: (json['user_turns'] as num).toInt(),
    avgWpm: (json['avg_wpm'] as num?)?.toDouble(),
    startedAt: DateTime.parse(json['started_at'] as String),
  );

  final String id;
  final ConversationKind kind;
  final String title;
  final Level? level;
  final ConversationStatus status;
  final int userTurns;
  final double? avgWpm;
  final DateTime startedAt;

  @override
  List<Object?> get props => [id, kind, title, level, status, userTurns, avgWpm, startedAt];
}

class ConversationSession extends Equatable {
  const ConversationSession({
    required this.summary,
    required this.context,
    this.questions = const [],
    required this.turns,
    this.report,
  });

  factory ConversationSession.fromJson(Map<String, dynamic> json) => ConversationSession(
    summary: ConversationSummary.fromJson(json),
    context: json['context'] as String? ?? '',
    questions: [for (final q in json['questions'] as List<dynamic>? ?? const []) q as String],
    turns: [for (final t in json['turns'] as List<dynamic>) ConversationTurn.fromJson(t as Map<String, dynamic>)],
    report: json['report'] == null ? null : SessionReport.fromJson(json['report'] as Map<String, dynamic>),
  );

  final ConversationSummary summary;
  final String context;
  final List<String> questions;
  final List<ConversationTurn> turns;
  final SessionReport? report;

  String get id => summary.id;
  ConversationStatus get status => summary.status;
  bool get pendingReply => turns.any((t) => t.isUser && t.pending);
  int get userTurnCount => turns.where((t) => t.isUser).length;

  ConversationSession copyWith({List<ConversationTurn>? turns}) => ConversationSession(
    summary: summary,
    context: context,
    questions: questions,
    turns: turns ?? this.turns,
    report: report,
  );

  /// Inserts or replaces [turn] (by id), keeping `seq` order.
  ConversationSession withTurn(ConversationTurn turn) {
    final next = [
      for (final t in turns)
        if (t.id != turn.id) t,
      turn,
    ]..sort((a, b) => a.seq.compareTo(b.seq));
    return copyWith(turns: next);
  }

  @override
  List<Object?> get props => [summary, context, questions, turns, report];
}

class ConversationPage {
  const ConversationPage(this.items, this.nextCursor);
  final List<ConversationSummary> items;
  final String? nextCursor;
}
