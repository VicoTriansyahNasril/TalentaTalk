import 'package:dio/dio.dart';

import '../config/env.dart';

/// Single configured Dio instance for the TalentaTalk API.
Dio createApiClient({String baseUrl = Env.apiUrl}) {
  return Dio(
    BaseOptions(
      baseUrl: baseUrl,
      connectTimeout: const Duration(seconds: 5),
      receiveTimeout: const Duration(seconds: 15),
      headers: {'Accept': 'application/json'},
    ),
  );
}
