import 'package:equatable/equatable.dart';

/// `PronunciationKind` with its Indonesian label.
enum PronunciationKind {
  phoneme('Fonem'),
  word('Kata'),
  sentence('Kalimat');

  const PronunciationKind(this.label);
  final String label;

  static PronunciationKind parse(String value) =>
      values.firstWhere((k) => k.name == value, orElse: () => PronunciationKind.word);
}

/// `CategorySummary` from `/v1/catalog/pronunciation/categories`.
class CategorySummary extends Equatable {
  const CategorySummary({required this.kind, required this.category, required this.itemCount});

  factory CategorySummary.fromJson(Map<String, dynamic> json) => CategorySummary(
    kind: PronunciationKind.parse(json['kind'] as String),
    category: json['category'] as String,
    itemCount: (json['item_count'] as num).toInt(),
  );

  final PronunciationKind kind;
  final String category;
  final int itemCount;

  @override
  List<Object?> get props => [kind, category, itemCount];
}

/// `PronunciationItem` (catalog).
class PracticeItem extends Equatable {
  const PracticeItem({
    required this.id,
    required this.kind,
    required this.category,
    required this.text,
    required this.ipa,
    this.meaning,
  });

  factory PracticeItem.fromJson(Map<String, dynamic> json) => PracticeItem(
    id: json['id'] as String,
    kind: PronunciationKind.parse(json['kind'] as String),
    category: json['category'] as String,
    text: json['text'] as String,
    ipa: json['ipa'] as String,
    meaning: json['meaning'] as String?,
  );

  final String id;
  final PronunciationKind kind;
  final String category;
  final String text;
  final String ipa;
  final String? meaning;

  @override
  List<Object?> get props => [id, kind, category, text, ipa, meaning];
}

class ItemPage {
  const ItemPage(this.items, this.nextCursor);
  final List<PracticeItem> items;
  final String? nextCursor;
}

enum PhonemeStatus { correct, substituted, missing, extra }

class PhonemeScore extends Equatable {
  const PhonemeScore({required this.expected, required this.spoken, required this.status});

  factory PhonemeScore.fromJson(Map<String, dynamic> json) => PhonemeScore(
    expected: json['expected'] as String,
    spoken: json['spoken'] as String,
    status: PhonemeStatus.values.byName(json['status'] as String),
  );

  final String expected;
  final String spoken;
  final PhonemeStatus status;

  @override
  List<Object?> get props => [expected, spoken, status];
}

enum AttemptStatus { queued, processing, done, failed }

/// `Attempt` from `/v1/pronunciation/attempts`.
class Attempt extends Equatable {
  const Attempt({
    required this.id,
    required this.status,
    required this.targetText,
    required this.targetIpa,
    this.score,
    this.spokenIpa,
    this.phonemes = const [],
    this.errorCode,
    this.modelVersion,
  });

  factory Attempt.fromJson(Map<String, dynamic> json) => Attempt(
    id: json['id'] as String,
    status: AttemptStatus.values.byName(json['status'] as String),
    targetText: json['target_text'] as String,
    targetIpa: json['target_ipa'] as String,
    score: (json['score'] as num?)?.toDouble(),
    spokenIpa: json['spoken_ipa'] as String?,
    phonemes: [
      for (final p in (json['phonemes'] as List<dynamic>? ?? const []))
        PhonemeScore.fromJson(p as Map<String, dynamic>),
    ],
    errorCode: json['error_code'] as String?,
    modelVersion: json['model_version'] as String?,
  );

  final String id;
  final AttemptStatus status;
  final String targetText;
  final String targetIpa;
  final double? score;
  final String? spokenIpa;
  final List<PhonemeScore> phonemes;
  final String? errorCode;
  final String? modelVersion;

  /// Scored by the development placeholder (no real speech recognition).
  bool get isPlaceholderScore => modelVersion?.startsWith('heuristic') ?? false;

  bool get finished => status == AttemptStatus.done || status == AttemptStatus.failed;

  /// Indonesian explanation for a failed attempt.
  String get errorMessage => switch (errorCode) {
    'audio_invalid' => 'Rekaman tidak bisa dinilai. Coba rekam ulang di tempat yang lebih tenang.',
    'ai_unavailable' => 'Layanan penilaian sedang tidak tersedia. Coba lagi nanti.',
    _ => 'Penilaian gagal. Coba lagi.',
  };

  @override
  List<Object?> get props => [id, status, targetText, targetIpa, score, spokenIpa, phonemes, errorCode, modelVersion];
}

sealed class PracticeFailure implements Exception {
  const PracticeFailure(this.message);
  final String message;
}

final class InvalidRecording extends PracticeFailure {
  const InvalidRecording(super.message);
}

final class TooManyAttempts extends PracticeFailure {
  TooManyAttempts(this.retryAfter) : super('Terlalu banyak percobaan. Coba lagi dalam ${retryAfter.inSeconds} detik.');
  final Duration retryAfter;
}

final class ItemUnavailable extends PracticeFailure {
  const ItemUnavailable() : super('Materi ini sudah tidak tersedia.');
}

final class PracticeNetworkFailure extends PracticeFailure {
  const PracticeNetworkFailure() : super('Tidak dapat terhubung ke server. Periksa koneksi Anda.');
}

/// 409: the exam session was already finished (answers can no longer be recorded).
final class SessionClosed extends PracticeFailure {
  const SessionClosed() : super('Sesi ujian sudah selesai.');
}

/// 404 with an explanation (e.g. "Pre-test belum tersedia") or a generic "not found".
final class NotAvailable extends PracticeFailure {
  const NotAvailable([super.message = 'Data tidak ditemukan.']);
}

/// 409 with the server's explanation (e.g. "Tunggu balasan sebelumnya").
final class ConflictFailure extends PracticeFailure {
  const ConflictFailure(super.message);
}
