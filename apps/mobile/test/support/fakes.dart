import 'package:dio/dio.dart';
import 'package:talentatalk_mobile/core/storage/token_storage.dart';

/// In-memory [TokenStorage] (secure storage has no test platform channel).
class MemoryTokenStorage implements TokenStorage {
  MemoryTokenStorage([this.token]);
  String? token;

  @override
  Future<String?> readRefreshToken() async => token;
  @override
  Future<void> writeRefreshToken(String value) async => token = value;
  @override
  Future<void> clear() async => token = null;
}

typedef Handler = Future<ResponseBody> Function(RequestOptions options);

/// Dio adapter answering from a route table keyed by `METHOD /path`.
class RouteAdapter implements HttpClientAdapter {
  RouteAdapter(this.routes);
  final Map<String, Handler> routes;
  final calls = <RequestOptions>[];

  int count(String key) => calls.where((c) => '${c.method} ${c.path}' == key).length;

  @override
  Future<ResponseBody> fetch(RequestOptions options, Stream<List<int>>? requestStream, Future<void>? cancelFuture) {
    calls.add(options);
    final handler = routes['${options.method} ${options.path}'];
    if (handler == null) return Future.value(ResponseBody.fromString('', 404));
    return handler(options);
  }

  @override
  void close({bool force = false}) {}
}

ResponseBody jsonBody(String body, [int status = 200, Map<String, List<String>> headers = const {}]) =>
    ResponseBody.fromString(
      body,
      status,
      headers: {
        Headers.contentTypeHeader: [Headers.jsonContentType],
        ...headers,
      },
    );

String tokenJson({String access = 'access-1', String refresh = 'refresh-1', String name = 'Sari'}) =>
    '{"access_token":"$access","refresh_token":"$refresh","token_type":"Bearer","expires_in":900,'
    '"user":{"id":"u1","name":"$name","email":"sari@example.com","role":"talent",'
    '"organization":{"id":"o1","name":"PT Contoh"}}}';

Dio dioWith(RouteAdapter adapter) => Dio(BaseOptions(baseUrl: 'http://api.test'))..httpClientAdapter = adapter;
