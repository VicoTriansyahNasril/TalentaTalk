import 'dart:io';

import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/features/practice/data/models.dart';
import 'package:talentatalk_mobile/features/practice/data/practice_repository.dart';

import '../../support/fakes.dart';
import 'support.dart';

void main() {
  test('parses categories and items', () async {
    final adapter = RouteAdapter({
      'GET /v1/catalog/pronunciation/categories': (_) async => jsonBody(categoriesJson),
      'GET /v1/catalog/pronunciation': (_) async => jsonBody('{"items":[$itemJson],"next_cursor":"i1"}'),
    });
    final repo = PracticeRepository(dioWith(adapter));

    final categories = await repo.categories(PronunciationKind.word);
    expect(categories.first, const CategorySummary(kind: PronunciationKind.word, category: 'θ', itemCount: 2));
    expect(adapter.calls.single.queryParameters, {'kind': 'word'});

    final page = await repo.items(PronunciationKind.word, 'θ', cursor: 'c0');
    expect(page.items.single.text, 'think');
    expect(page.items.single.meaning, 'berpikir');
    expect(page.nextCursor, 'i1');
    expect(adapter.calls.last.queryParameters, {'kind': 'word', 'category': 'θ', 'limit': 50, 'cursor': 'c0'});
  });

  test('submit sends multipart with item id and audio', () async {
    final adapter = RouteAdapter({'POST /v1/pronunciation/attempts': (_) async => jsonBody(attemptJson(), 202)});
    final file = File('${Directory.systemTemp.path}/tt_repo_test.wav')..writeAsBytesSync([1, 2, 3]);
    addTearDown(() => file.existsSync() ? file.deleteSync() : null);

    final attempt = await PracticeRepository(dioWith(adapter)).submit('i1', file.path);
    expect(attempt.status, AttemptStatus.queued);
    final form = adapter.calls.single.data as FormData;
    expect(form.fields.map((f) => '${f.key}=${f.value}'), ['item_id=i1']);
    expect(form.files.single.key, 'audio');
    expect(form.files.single.value.contentType.toString(), 'audio/wav');
  });

  test('parses a scored attempt', () async {
    final adapter = RouteAdapter({
      'GET /v1/pronunciation/attempts/a1': (_) async => jsonBody(attemptJson(status: 'done', scored: true)),
    });
    final attempt = await PracticeRepository(dioWith(adapter)).attempt('a1');
    expect(attempt.score, 75.0);
    expect(attempt.phonemes.map((p) => p.status), [
      PhonemeStatus.substituted,
      PhonemeStatus.correct,
      PhonemeStatus.missing,
      PhonemeStatus.extra,
    ]);
    expect(attempt.isPlaceholderScore, isTrue);
  });

  test('maps 422, 429, 404 and network errors', () async {
    var status = 422;
    final adapter = RouteAdapter({
      'GET /v1/pronunciation/attempts/x': (_) async => switch (status) {
        422 => jsonBody('{"status":422,"errors":[{"field":"audio","message":"Rekaman terlalu pendek"}]}', 422),
        429 => jsonBody('{"status":429}', 429, {
          'retry-after': ['30'],
        }),
        404 => jsonBody('{"status":404}', 404),
        _ => throw DioException.connectionError(requestOptions: RequestOptions(), reason: 'offline'),
      },
    });
    final repo = PracticeRepository(dioWith(adapter));
    await expectLater(
      repo.attempt('x'),
      throwsA(isA<InvalidRecording>().having((e) => e.message, 'message', 'Rekaman terlalu pendek')),
    );
    status = 429;
    await expectLater(
      repo.attempt('x'),
      throwsA(isA<TooManyAttempts>().having((e) => e.retryAfter, 'retryAfter', const Duration(seconds: 30))),
    );
    status = 404;
    await expectLater(repo.attempt('x'), throwsA(isA<ItemUnavailable>()));
    status = 0;
    await expectLater(repo.attempt('x'), throwsA(isA<PracticeNetworkFailure>()));
  });
}
