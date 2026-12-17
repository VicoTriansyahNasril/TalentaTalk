import '../../exams/data/models.dart' show Level;

enum HistoryKind {
  practice('Latihan'),
  exam('Ujian'),
  placement('Pre-test'),
  conversation('Percakapan'),
  interview('Wawancara');

  const HistoryKind(this.label);
  final String label;

  static HistoryKind parse(String value) => values.firstWhere((k) => k.name == value, orElse: () => practice);
}

double? _num(Object? v) => (v as num?)?.toDouble();

class DailyCount {
  const DailyCount(this.date, this.count);
  final DateTime date;
  final int count;
}

/// `GET /v1/me/progress`.
class ProgressStats {
  const ProgressStats({
    required this.placementStatus,
    this.placementLevel,
    this.placementScore,
    required this.practiceScored,
    this.practiceAverage,
    this.practiceBest,
    required this.examsCompleted,
    this.examsAverage,
    this.examsLatest,
    required this.conversations,
    required this.interviews,
    this.averageWpm,
    required this.activeDays30,
    required this.streakDays,
    this.lastActiveAt,
    required this.daily,
  });

  factory ProgressStats.fromJson(Map<String, dynamic> json) {
    final placement = json['placement'] as Map<String, dynamic>;
    final practice = json['practice'] as Map<String, dynamic>;
    final exams = json['exams'] as Map<String, dynamic>;
    final conv = json['conversations'] as Map<String, dynamic>;
    final activity = json['activity'] as Map<String, dynamic>;
    final last = activity['last_active_at'] as String?;
    return ProgressStats(
      placementStatus: placement['status'] as String,
      placementLevel: Level.parse(placement['level'] as String?),
      placementScore: _num(placement['score']),
      practiceScored: practice['scored'] as int,
      practiceAverage: _num(practice['average_score']),
      practiceBest: _num(practice['best_score']),
      examsCompleted: exams['completed'] as int,
      examsAverage: _num(exams['average_score']),
      examsLatest: _num(exams['latest_score']),
      conversations: conv['conversations'] as int,
      interviews: conv['interviews'] as int,
      averageWpm: _num(conv['average_wpm']),
      activeDays30: activity['active_days_30'] as int,
      streakDays: activity['streak_days'] as int,
      lastActiveAt: last == null ? null : DateTime.parse(last),
      daily: [
        for (final d in activity['daily'] as List<dynamic>)
          DailyCount(DateTime.parse((d as Map<String, dynamic>)['date'] as String), d['count'] as int),
      ],
    );
  }

  /// `none`, `completed` or `skipped`.
  final String placementStatus;
  final Level? placementLevel;
  final double? placementScore;
  final int practiceScored;
  final double? practiceAverage;
  final double? practiceBest;
  final int examsCompleted;
  final double? examsAverage;
  final double? examsLatest;
  final int conversations;
  final int interviews;
  final double? averageWpm;
  final int activeDays30;
  final int streakDays;
  final DateTime? lastActiveAt;
  final List<DailyCount> daily;
}

class HistoryItem {
  const HistoryItem({
    required this.id,
    required this.kind,
    required this.title,
    required this.status,
    this.score,
    this.wpm,
    this.level,
    required this.at,
  });

  factory HistoryItem.fromJson(Map<String, dynamic> json) => HistoryItem(
    id: json['id'] as String,
    kind: HistoryKind.parse(json['kind'] as String),
    title: json['title'] as String,
    status: json['status'] as String,
    score: _num(json['score']),
    wpm: _num(json['wpm']),
    level: Level.parse(json['level'] as String?),
    at: DateTime.parse(json['at'] as String),
  );

  final String id;
  final HistoryKind kind;
  final String title;
  final String status;
  final double? score;
  final double? wpm;
  final Level? level;
  final DateTime at;

  /// Where tapping the row leads (practice attempts have no own page).
  String? get location => switch (kind) {
    HistoryKind.practice => null,
    HistoryKind.exam || HistoryKind.placement => status == 'in_progress' ? '/exams/session/$id' : '/exams/result/$id',
    HistoryKind.conversation ||
    HistoryKind.interview => status == 'active' ? '/conversation/$id' : '/conversation/$id/summary',
  };

  String get statusLabel => switch (status) {
    'queued' || 'processing' || 'scoring' => 'Dinilai…',
    'failed' => 'Gagal',
    'in_progress' || 'active' => 'Berjalan',
    'summarizing' => 'Diringkas…',
    _ => 'Selesai',
  };
}

class HistoryFeed {
  const HistoryFeed(this.items, this.nextCursor);
  final List<HistoryItem> items;
  final String? nextCursor;
}
