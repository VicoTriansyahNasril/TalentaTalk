import 'package:dio/dio.dart';

import '../../exams/data/models.dart' show Level;
import '../../practice/data/models.dart';
import 'models.dart';

/// Conversations and mock interviews (authenticated Dio).
class ConversationRepository {
  ConversationRepository(this._dio);

  final Dio _dio;

  Future<List<ConversationTopic>> topics({Level? level}) => _guard(() async {
    final res = await _dio.get<List<dynamic>>(
      '/v1/catalog/conversation-topics',
      queryParameters: {'level': ?level?.name},
    );
    return [for (final t in res.data!) ConversationTopic.fromJson(t as Map<String, dynamic>)];
  });

  Future<ConversationSession> start(ConversationKind kind, {String? topicId}) => _guard(() async {
    final res = await _dio.post<Map<String, dynamic>>(
      '/v1/conversations',
      data: {'kind': kind.name, 'topic_id': ?topicId},
    );
    return ConversationSession.fromJson(res.data!);
  });

  Future<ConversationSession> session(String id) => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>('/v1/conversations/$id');
    return ConversationSession.fromJson(res.data!);
  });

  Future<ConversationTurn> sendText(String id, String text) => _guard(() async {
    final res = await _dio.post<Map<String, dynamic>>(
      '/v1/conversations/$id/turns',
      data: FormData.fromMap({'text': text}),
    );
    return ConversationTurn.fromJson(res.data!);
  });

  /// Uploads the WAV at [path] as the next turn; transcription and the reply follow in the background.
  Future<ConversationTurn> sendAudio(String id, String path) => _guard(() async {
    final form = FormData.fromMap({
      'audio': await MultipartFile.fromFile(path, filename: 'jawaban.wav', contentType: DioMediaType('audio', 'wav')),
    });
    final res = await _dio.post<Map<String, dynamic>>('/v1/conversations/$id/turns', data: form);
    return ConversationTurn.fromJson(res.data!);
  });

  Future<ConversationSession> end(String id) => _guard(() async {
    final res = await _dio.post<Map<String, dynamic>>('/v1/conversations/$id/end');
    return ConversationSession.fromJson(res.data!);
  });

  Future<ConversationPage> history({String? cursor, ConversationKind? kind}) => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>(
      '/v1/conversations',
      queryParameters: {'limit': 20, 'cursor': ?cursor, 'kind': ?kind?.name},
    );
    final data = res.data!;
    return ConversationPage([
      for (final s in data['items'] as List<dynamic>) ConversationSummary.fromJson(s as Map<String, dynamic>),
    ], data['next_cursor'] as String?);
  });

  Future<T> _guard<T>(Future<T> Function() call) async {
    try {
      return await call();
    } on DioException catch (e) {
      final res = e.response;
      final problem = res?.data is Map ? res!.data as Map : const {};
      final detail = problem['detail'] as String?;
      switch (res?.statusCode) {
        case 404:
          throw detail == null ? const NotAvailable() : NotAvailable(detail);
        case 409:
          throw ConflictFailure(detail ?? 'Sesi sudah selesai.');
        case 413:
          throw const InvalidRecording('Rekaman terlalu besar.');
        case 422:
          final errors = problem['errors'] as List<dynamic>?;
          final message = (errors?.firstOrNull as Map?)?['message'] as String?;
          throw InvalidRecording(message ?? 'Jawaban tidak valid.');
        case 429:
          final seconds = int.tryParse(res?.headers.value('retry-after') ?? '') ?? 60;
          throw TooManyAttempts(Duration(seconds: seconds));
        default:
          throw const PracticeNetworkFailure();
      }
    }
  }
}
