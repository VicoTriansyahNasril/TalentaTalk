import 'package:dio/dio.dart';

import 'models.dart';

/// Catalog reads and pronunciation attempts (authenticated Dio).
class PracticeRepository {
  PracticeRepository(this._dio);

  final Dio _dio;

  Future<List<CategorySummary>> categories(PronunciationKind kind) => _guard(() async {
    final res = await _dio.get<List<dynamic>>(
      '/v1/catalog/pronunciation/categories',
      queryParameters: {'kind': kind.name},
    );
    return [for (final c in res.data!) CategorySummary.fromJson(c as Map<String, dynamic>)];
  });

  Future<ItemPage> items(PronunciationKind kind, String category, {String? cursor}) => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>(
      '/v1/catalog/pronunciation',
      queryParameters: {'kind': kind.name, 'category': category, 'limit': 50, 'cursor': ?cursor},
    );
    final data = res.data!;
    return ItemPage([
      for (final i in data['items'] as List<dynamic>) PracticeItem.fromJson(i as Map<String, dynamic>),
    ], data['next_cursor'] as String?);
  });

  /// Uploads the WAV at [path]; scoring continues in the background.
  Future<Attempt> submit(String itemId, String path) => _guard(() async {
    final form = FormData.fromMap({
      'item_id': itemId,
      'audio': await MultipartFile.fromFile(path, filename: 'rekaman.wav', contentType: DioMediaType('audio', 'wav')),
    });
    final res = await _dio.post<Map<String, dynamic>>('/v1/pronunciation/attempts', data: form);
    return Attempt.fromJson(res.data!);
  });

  Future<Attempt> attempt(String id) => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>('/v1/pronunciation/attempts/$id');
    return Attempt.fromJson(res.data!);
  });

  Future<T> _guard<T>(Future<T> Function() call) async {
    try {
      return await call();
    } on DioException catch (e) {
      final res = e.response;
      switch (res?.statusCode) {
        case 404:
          throw const ItemUnavailable();
        case 413:
          throw const InvalidRecording('Rekaman terlalu besar.');
        case 422:
          final errors = (res?.data is Map ? (res!.data as Map)['errors'] : null) as List<dynamic>?;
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
