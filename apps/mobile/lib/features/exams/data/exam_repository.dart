import 'package:dio/dio.dart';

import '../../practice/data/models.dart';
import 'models.dart';

/// Exams, the placement pre-test and their history (authenticated Dio).
class ExamRepository {
  ExamRepository(this._dio);

  final Dio _dio;

  /// Active exam sets for regular exams (placement sets are left out).
  Future<List<ExamSetSummary>> examSets() => _guard(() async {
    final res = await _dio.get<List<dynamic>>('/v1/catalog/exam-sets');
    return [
      for (final s in res.data!)
        if (!isPlacementCategory((s as Map<String, dynamic>)['category'] as String)) ExamSetSummary.fromJson(s),
    ];
  });

  Future<ExamSession> start(String examSetId) => _guard(() async {
    final res = await _dio.post<Map<String, dynamic>>('/v1/exam-sessions', data: {'exam_set_id': examSetId});
    return ExamSession.fromJson(res.data!);
  });

  Future<ExamSession> session(String id) => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>('/v1/exam-sessions/$id');
    return ExamSession.fromJson(res.data!);
  });

  /// Uploads the WAV at [path] as the answer for [position]; scoring continues in the background.
  Future<Attempt> answer(String sessionId, int position, String path) => _guard(() async {
    final form = FormData.fromMap({
      'audio': await MultipartFile.fromFile(path, filename: 'jawaban.wav', contentType: DioMediaType('audio', 'wav')),
    });
    final res = await _dio.post<Map<String, dynamic>>('/v1/exam-sessions/$sessionId/answers/$position', data: form);
    return Attempt.fromJson(res.data!);
  });

  Future<ExamSession> finish(String id) => _guard(() async {
    final res = await _dio.post<Map<String, dynamic>>('/v1/exam-sessions/$id/finish');
    return ExamSession.fromJson(res.data!);
  });

  Future<SessionPage> history({String? cursor}) => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>(
      '/v1/exam-sessions',
      queryParameters: {'limit': 20, 'cursor': ?cursor},
    );
    final data = res.data!;
    return SessionPage([
      for (final s in data['items'] as List<dynamic>) ExamSessionSummary.fromJson(s as Map<String, dynamic>),
    ], data['next_cursor'] as String?);
  });

  Future<PlacementStatus> placement() => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>('/v1/placement');
    return PlacementStatus.fromJson(res.data!);
  });

  Future<ExamSession> startPlacement() => _guard(() async {
    final res = await _dio.post<Map<String, dynamic>>('/v1/placement/start');
    return ExamSession.fromJson(res.data!);
  });

  Future<PlacementStatus> skipPlacement() => _guard(() async {
    final res = await _dio.post<Map<String, dynamic>>('/v1/placement/skip');
    return PlacementStatus.fromJson(res.data!);
  });

  Future<T> _guard<T>(Future<T> Function() call) async {
    try {
      return await call();
    } on DioException catch (e) {
      final res = e.response;
      final problem = res?.data is Map ? res!.data as Map : const {};
      switch (res?.statusCode) {
        case 404:
          final detail = problem['detail'] as String?;
          throw detail == null ? const NotAvailable() : NotAvailable(detail);
        case 409:
          throw const SessionClosed();
        case 413:
          throw const InvalidRecording('Rekaman terlalu besar.');
        case 422:
          final errors = problem['errors'] as List<dynamic>?;
          final message = (errors?.firstOrNull as Map?)?['message'] as String?;
          throw InvalidRecording(message ?? 'Rekaman tidak valid.');
        case 429:
          final seconds = int.tryParse(res?.headers.value('retry-after') ?? '') ?? 60;
          throw TooManyAttempts(Duration(seconds: seconds));
        default:
          throw const PracticeNetworkFailure();
      }
    }
  }
}
