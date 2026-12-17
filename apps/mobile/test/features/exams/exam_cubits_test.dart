import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/core/realtime/events.dart';
import 'package:talentatalk_mobile/features/exams/data/exam_repository.dart';
import 'package:talentatalk_mobile/features/exams/data/models.dart';
import 'package:talentatalk_mobile/features/exams/presentation/exam_result_cubit.dart';
import 'package:talentatalk_mobile/features/exams/presentation/exam_run_cubit.dart';
import 'package:talentatalk_mobile/features/exams/presentation/placement_cubit.dart';

import '../../support/fakes.dart';
import '../practice/support.dart' show attemptJson;
import 'support.dart';
import '../../support/realtime.dart';

ExamRepository repoWith(Map<String, Handler> routes) => ExamRepository(dioWith(RouteAdapter(routes)));

void main() {
  group('ExamRunCubit', () {
    test('record → upload → advance to the next unanswered sentence', () async {
      final adapter = RouteAdapter({
        'GET /v1/exam-sessions/x1': (_) async => jsonBody(
          sessionJson(
            answered: 1,
            answers: [
              answerJson(1),
              answerJson(2, outcome: 'pending'),
              answerJson(3),
            ],
          ),
        ),
        'POST /v1/exam-sessions/x1/answers/1': (_) async => jsonBody(attemptJson(), 202),
      });
      final recorder = FakeRecorder();
      final cubit = ExamRunCubit(repository: ExamRepository(dioWith(adapter)), recorder: recorder, sessionId: 'x1');
      addTearDown(cubit.close);

      await cubit.load();
      expect(cubit.state.phase, ExamPhase.idle);
      expect(cubit.state.index, 0);
      expect(cubit.state.answered, {2});

      await cubit.startRecording();
      expect(cubit.state.phase, ExamPhase.recording);
      await cubit.stopRecording();
      expect(cubit.state.phase, ExamPhase.idle);
      expect(cubit.state.answered, {1, 2});
      expect(cubit.state.index, 2, reason: 'skips the already answered sentence 2');
      expect(cubit.state.message, ExamRunCubit.saved);
      expect(adapter.count('POST /v1/exam-sessions/x1/answers/1'), 1);
      expect(recorder.starts, 1);
    });

    test('finish moves to finished; a closed session finishes too', () async {
      final cubit = ExamRunCubit(
        repository: repoWith({
          'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson()),
          'POST /v1/exam-sessions/x1/finish': (_) async => jsonBody(sessionJson(status: 'scoring')),
          'POST /v1/exam-sessions/x1/answers/1': (_) async => jsonBody('{"status":409}', 409),
        }),
        recorder: FakeRecorder(),
        sessionId: 'x1',
      );
      addTearDown(cubit.close);
      await cubit.load();
      expect(cubit.state.unansweredCount, 3);
      await cubit.startRecording();
      await cubit.stopRecording();
      expect(cubit.state.phase, ExamPhase.finished);

      final other = ExamRunCubit(
        repository: repoWith({
          'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson()),
          'POST /v1/exam-sessions/x1/finish': (_) async => jsonBody(sessionJson(status: 'scoring')),
        }),
        recorder: FakeRecorder(),
        sessionId: 'x1',
      );
      addTearDown(other.close);
      await other.load();
      await other.finish();
      expect(other.state.phase, ExamPhase.finished);
      expect(other.state.session!.status, SessionStatus.scoring);
    });

    test('permission denied keeps the sentence open with a message', () async {
      final cubit = ExamRunCubit(
        repository: repoWith({'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson())}),
        recorder: FakeRecorder(permission: false),
        sessionId: 'x1',
      );
      addTearDown(cubit.close);
      await cubit.load();
      await cubit.startRecording();
      expect(cubit.state.phase, ExamPhase.idle);
      expect(cubit.state.message, ExamRunCubit.permissionDenied);
    });

    test('a finished session opens as finished; navigation stays in range', () async {
      final cubit = ExamRunCubit(
        repository: repoWith({'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson(status: 'scoring'))}),
        recorder: FakeRecorder(),
        sessionId: 'x1',
      );
      addTearDown(cubit.close);
      await cubit.load();
      expect(cubit.state.phase, ExamPhase.finished);

      final open = ExamRunCubit(
        repository: repoWith({'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson())}),
        recorder: FakeRecorder(),
        sessionId: 'x1',
      );
      addTearDown(open.close);
      await open.load();
      open.previous();
      expect(open.state.index, 0);
      open
        ..next()
        ..next()
        ..next();
      expect(open.state.index, 2);
      expect(open.state.isLast, isTrue);
    });

    test('auto-stops at the maximum duration', () async {
      final cubit = ExamRunCubit(
        repository: repoWith({
          'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson()),
          'POST /v1/exam-sessions/x1/answers/1': (_) async => jsonBody(attemptJson(), 202),
        }),
        recorder: FakeRecorder(),
        sessionId: 'x1',
        maxDuration: const Duration(milliseconds: 30),
        tick: const Duration(milliseconds: 10),
      );
      addTearDown(cubit.close);
      await cubit.load();
      await cubit.startRecording();
      await Future<void>.delayed(const Duration(milliseconds: 120));
      expect(cubit.state.answered, {1});
    });
  });

  group('ExamResultCubit', () {
    test('polls until completed', () async {
      var calls = 0;
      final cubit = ExamResultCubit(
        repository: repoWith({
          'GET /v1/exam-sessions/x1': (_) async =>
              jsonBody(++calls < 3 ? sessionJson(status: 'scoring') : completedJson()),
        }),
        sessionId: 'x1',
        pollInterval: Duration.zero,
      );
      addTearDown(cubit.close);
      final states = <ExamResultState>[];
      final sub = cubit.stream.listen(states.add);
      await cubit.load();
      await sub.cancel();
      expect(states.whereType<ResultWaiting>(), isNotEmpty);
      expect(cubit.state, isA<ResultReady>());
      expect(calls, 3);
    });

    test('exam_session.completed reloads at once', () async {
      final realtime = FakeRealtimeClient();
      addTearDown(realtime.dispose);
      var calls = 0;
      final cubit = ExamResultCubit(
        repository: repoWith({
          'GET /v1/exam-sessions/x1': (_) async =>
              jsonBody(++calls < 2 ? sessionJson(status: 'scoring') : completedJson()),
        }),
        sessionId: 'x1',
        pollInterval: const Duration(minutes: 1),
        events: realtime.events,
      );
      addTearDown(cubit.close);
      final loading = cubit.load();
      await pumpEventQueue();
      expect(cubit.state, isA<ResultWaiting>());
      realtime.emit(const ExamSessionCompleted('x1'));
      await loading;
      expect(cubit.state, isA<ResultReady>());
      expect(calls, 2);
    });

    test('gives up after the poll limit', () async {
      final cubit = ExamResultCubit(
        repository: repoWith({'GET /v1/exam-sessions/x1': (_) async => jsonBody(sessionJson(status: 'scoring'))}),
        sessionId: 'x1',
        pollInterval: Duration.zero,
        maxPolls: 2,
      );
      addTearDown(cubit.close);
      await cubit.load();
      expect(cubit.state, const ResultError(ExamResultCubit.timeout));
    });
  });

  group('PlacementCubit', () {
    test('onboarding turn is taken once and only when needed', () async {
      final cubit = PlacementCubit(repoWith({'GET /v1/placement': (_) async => jsonBody(placementJson())}));
      addTearDown(cubit.close);
      expect(cubit.takeOnboardingTurn(), isFalse, reason: 'not loaded yet');
      await cubit.load();
      expect(cubit.takeOnboardingTurn(), isTrue);
      expect(cubit.takeOnboardingTurn(), isFalse);

      for (final json in [
        placementJson(available: false),
        placementJson(pending: 'x1'),
        placementJson(status: 'completed', level: 'advanced', score: 80),
      ]) {
        final other = PlacementCubit(repoWith({'GET /v1/placement': (_) async => jsonBody(json)}));
        addTearDown(other.close);
        await other.load();
        expect(other.takeOnboardingTurn(), isFalse, reason: json);
      }
    });

    test('errors are shown', () async {
      final cubit = PlacementCubit(repoWith({}));
      addTearDown(cubit.close);
      await cubit.load();
      expect(cubit.state, isA<PlacementError>());
    });
  });
}
