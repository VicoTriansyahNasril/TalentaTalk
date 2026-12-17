import 'package:dio/dio.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/features/exams/data/exam_repository.dart';
import 'package:talentatalk_mobile/features/exams/data/models.dart';
import 'package:talentatalk_mobile/features/practice/data/models.dart';

import '../../support/fakes.dart';
import '../practice/support.dart' show attemptJson;
import 'support.dart';

void main() {
  test('exam sets leave out placement sets', () async {
    final repo = ExamRepository(
      dioWith(RouteAdapter({'GET /v1/catalog/exam-sets': (_) async => jsonBody(examSetsJson)})),
    );
    final sets = await repo.examSets();
    expect(sets.map((s) => s.id), ['s1']);
    expect(sets.single.itemCount, 3);
    expect(isPlacementCategory(' Pre-Test '), isTrue);
  });

  test('parses a completed session with result and weak phonemes', () async {
    final repo = ExamRepository(
      dioWith(
        RouteAdapter({
          'GET /v1/exam-sessions/x1': (_) async => jsonBody(completedJson(purpose: 'placement', level: 'beginner')),
        }),
      ),
    );
    final session = await repo.session('x1');
    expect(session.status, SessionStatus.completed);
    expect(session.summary.purpose, ExamPurpose.placement);
    expect(session.answers[0].outcome, AnswerOutcome.scored);
    expect(session.answers[0].attempt!.score, 75);
    expect(session.answers[1].answered, isFalse);
    expect(session.result!.score, 37.5);
    expect(session.result!.level, Level.beginner);
    expect(session.result!.weakPhonemes.first, const WeakPhoneme(phoneme: 'θ', errors: 2, occurrences: 3));
    expect(session.hasPlaceholderScores, isTrue);
  });

  test('answer posts multipart audio to the position', () async {
    late RequestOptions sent;
    final repo = ExamRepository(
      dioWith(
        RouteAdapter({
          'POST /v1/exam-sessions/x1/answers/2': (o) async {
            sent = o;
            return jsonBody(attemptJson(), 202);
          },
        }),
      ),
    );
    final recorder = FakeRecorder();
    final path = await recorder.stop();
    final attempt = await repo.answer('x1', 2, path!);
    expect(attempt.status, AttemptStatus.queued);
    final form = sent.data as FormData;
    expect(form.files.single.key, 'audio');
    expect(form.files.single.value.contentType.toString(), 'audio/wav');
  });

  test('maps 404 detail, 409 and 422', () async {
    final repo = ExamRepository(
      dioWith(
        RouteAdapter({
          'POST /v1/placement/start': (_) async =>
              jsonBody('{"status":404,"title":"Not Found","detail":"Pre-test belum tersedia"}', 404),
          'POST /v1/exam-sessions/x1/finish': (_) async => jsonBody('{"status":404}', 404),
          'POST /v1/exam-sessions/x1/answers/1': (_) async => jsonBody('{"status":409}', 409),
          'POST /v1/exam-sessions/x2/answers/1': (_) async =>
              jsonBody('{"status":422,"errors":[{"field":"audio","message":"Rekaman terlalu pendek"}]}', 422),
        }),
      ),
    );
    await expectLater(
      repo.startPlacement(),
      throwsA(isA<NotAvailable>().having((f) => f.message, 'message', 'Pre-test belum tersedia')),
    );
    await expectLater(repo.finish('x1'), throwsA(isA<NotAvailable>()));
    final path = (await FakeRecorder().stop())!;
    await expectLater(repo.answer('x1', 1, path), throwsA(isA<SessionClosed>()));
    final path2 = (await FakeRecorder().stop())!;
    await expectLater(
      repo.answer('x2', 1, path2),
      throwsA(isA<InvalidRecording>().having((f) => f.message, 'message', 'Rekaman terlalu pendek')),
    );
  });

  test('placement status and history', () async {
    final repo = ExamRepository(
      dioWith(
        RouteAdapter({
          'GET /v1/placement': (_) async => jsonBody(placementJson()),
          'POST /v1/placement/skip': (_) async => jsonBody(placementJson(status: 'skipped', level: 'beginner')),
          'GET /v1/exam-sessions': (o) async =>
              jsonBody(historyJson(next: o.queryParameters['cursor'] == null ? 'x1' : null)),
        }),
      ),
    );
    final status = await repo.placement();
    expect(status.state, PlacementState.none);
    expect(status.needsOnboarding, isTrue);
    final skipped = await repo.skipPlacement();
    expect(skipped.state, PlacementState.skipped);
    expect(skipped.level, Level.beginner);
    expect(skipped.needsOnboarding, isFalse);
    final page = await repo.history();
    expect(page.items.first.purpose, ExamPurpose.placement);
    expect(page.items.first.level, Level.intermediate);
    expect(page.nextCursor, 'x1');
    expect((await repo.history(cursor: 'x1')).nextCursor, isNull);
  });
}
