/// Events pushed by the API over `GET /v1/ws` (JSON objects tagged by `type`).
///
/// Conversation turns stay raw JSON maps here; the conversation feature parses them, so the core
/// layer does not depend on feature models.
sealed class RealtimeEvent {
  const RealtimeEvent();

  /// `null` for unknown or malformed messages (newer servers may add event types).
  static RealtimeEvent? parse(Object? json) {
    if (json is! Map<String, dynamic>) return null;
    String? s(String key) => json[key] is String ? json[key] as String : null;
    Map<String, dynamic>? m(String key) => json[key] is Map<String, dynamic> ? json[key] as Map<String, dynamic> : null;
    final session = s('session_id');
    return switch (s('type')) {
      'ready' => const RealtimeReady(),
      'attempt.updated' when s('attempt_id') != null && s('status') != null => AttemptUpdated(
        attemptId: s('attempt_id')!,
        status: s('status')!,
        score: (json['score'] as num?)?.toDouble(),
      ),
      'exam_session.completed' when session != null => ExamSessionCompleted(session),
      'conversation.transcript' when session != null && m('turn') != null => ConversationTranscript(
        session,
        m('turn')!,
      ),
      'conversation.delta' when session != null && s('reply_to') != null && s('delta') != null => ConversationDelta(
        sessionId: session,
        replyTo: s('reply_to')!,
        delta: s('delta')!,
      ),
      'conversation.reset' when session != null && s('reply_to') != null => ConversationReset(session, s('reply_to')!),
      'conversation.reply' when session != null && m('user_turn') != null && m('assistant_turn') != null =>
        ConversationReplied(sessionId: session, userTurn: m('user_turn')!, assistantTurn: m('assistant_turn')!),
      'conversation.failed' when session != null && m('turn') != null => ConversationFailed(session, m('turn')!),
      'conversation.completed' when session != null => ConversationCompleted(session),
      _ => null,
    };
  }
}

/// The socket is subscribed; state may have changed while disconnected, so re-read it.
final class RealtimeReady extends RealtimeEvent {
  const RealtimeReady();
}

final class AttemptUpdated extends RealtimeEvent {
  const AttemptUpdated({required this.attemptId, required this.status, this.score});
  final String attemptId;
  final String status;
  final double? score;
}

final class ExamSessionCompleted extends RealtimeEvent {
  const ExamSessionCompleted(this.sessionId);
  final String sessionId;
}

final class ConversationTranscript extends RealtimeEvent {
  const ConversationTranscript(this.sessionId, this.turn);
  final String sessionId;
  final Map<String, dynamic> turn;
}

final class ConversationDelta extends RealtimeEvent {
  const ConversationDelta({required this.sessionId, required this.replyTo, required this.delta});
  final String sessionId;
  final String replyTo;
  final String delta;
}

final class ConversationReset extends RealtimeEvent {
  const ConversationReset(this.sessionId, this.replyTo);
  final String sessionId;
  final String replyTo;
}

final class ConversationReplied extends RealtimeEvent {
  const ConversationReplied({required this.sessionId, required this.userTurn, required this.assistantTurn});
  final String sessionId;
  final Map<String, dynamic> userTurn;
  final Map<String, dynamic> assistantTurn;
}

final class ConversationFailed extends RealtimeEvent {
  const ConversationFailed(this.sessionId, this.turn);
  final String sessionId;
  final Map<String, dynamic> turn;
}

final class ConversationCompleted extends RealtimeEvent {
  const ConversationCompleted(this.sessionId);
  final String sessionId;
}
