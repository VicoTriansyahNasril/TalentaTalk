import 'package:dio/dio.dart';

import '../../practice/data/models.dart';
import 'models.dart';

/// Own statistics and the history of all sessions (authenticated Dio).
class ProgressRepository {
  ProgressRepository(this._dio);

  final Dio _dio;

  Future<ProgressStats> progress() => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>('/v1/me/progress');
    return ProgressStats.fromJson(res.data!);
  });

  Future<HistoryFeed> history({String? cursor, HistoryKind? kind}) => _guard(() async {
    final res = await _dio.get<Map<String, dynamic>>(
      '/v1/me/history',
      queryParameters: {'limit': 20, 'cursor': ?cursor, 'kind': ?kind?.name},
    );
    final data = res.data!;
    return HistoryFeed([
      for (final i in data['items'] as List<dynamic>) HistoryItem.fromJson(i as Map<String, dynamic>),
    ], data['next_cursor'] as String?);
  });

  Future<T> _guard<T>(Future<T> Function() call) async {
    try {
      return await call();
    } on DioException catch (e) {
      throw switch (e.response?.statusCode) {
        403 || 404 => const NotAvailable('Statistik belum tersedia untuk akun ini.'),
        _ => const PracticeNetworkFailure(),
      };
    }
  }
}
