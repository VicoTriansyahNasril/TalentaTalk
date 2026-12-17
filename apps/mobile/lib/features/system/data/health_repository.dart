import 'package:dio/dio.dart';

class ApiHealth {
  const ApiHealth({required this.status, required this.version});

  factory ApiHealth.fromJson(Map<String, dynamic> json) =>
      ApiHealth(status: json['status'] as String, version: json['version'] as String);

  final String status;
  final String version;
}

class HealthRepository {
  HealthRepository(this._dio);

  final Dio _dio;

  Future<ApiHealth> fetch() async {
    final res = await _dio.get<Map<String, dynamic>>('/health');
    return ApiHealth.fromJson(res.data!);
  }
}
