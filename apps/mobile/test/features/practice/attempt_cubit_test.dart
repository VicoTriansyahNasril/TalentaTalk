import 'dart:io';
import 'dart:math' as math;

import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/core/realtime/events.dart';
import 'package:talentatalk_mobile/features/practice/data/models.dart';
import 'package:talentatalk_mobile/features/practice/data/practice_repository.dart';
import 'package:talentatalk_mobile/features/practice/presentation/attempt_cubit.dart';

import '../../support/fakes.dart';
import '../../support/realtime.dart';
import 'support.dart';

void main() {
  late FakeRecorder recorder;
  setUp(() => recorder = FakeRecorder());

  AttemptCubit cubit(RouteAdapter adapter, {Duration maxDuration = const Duration(seconds: 15)}) => AttemptCubit(
    repository: PracticeRepository(dioWith(adapter)),
    recorder: recorder,
    itemId: 'i1',
    maxDuration: maxDuration,
    tick: const Duration(milliseconds: 10),
    pollInterval: Duration.zero,
    maxPolls: 3,
  );

  RouteAdapter scoring(List<String> polls) {
    var i = 0;
    return RouteAdapter({
      'POST /v1/pronunciation/attempts': (_) async => jsonBody(attemptJson(), 202),
      'GET /v1/pronunciation/attempts/a1': (_) async => jsonBody(polls[math.min(i++, polls.length - 1)]),
    });
  }

  blocTest<AttemptCubit, AttemptState>(
    'record, stop, upload and poll until scored; the temp file is deleted',
    build: () =>
        cubit(scoring([attemptJson(), attemptJson(status: 'processing'), attemptJson(status: 'done', scored: true)])),
    act: (c) async {
      await c.startRecording();
      await c.stopRecording();
    },
    expect: () => [
      const AttemptRecording(Duration.zero),
      const AttemptUploading(),
      const AttemptScoring(),
      isA<AttemptScored>().having((s) => s.attempt.score, 'score', 75.0),
    ],
    verify: (_) => expect(File(recorder.lastPath!).existsSync(), isFalse),
  );

  blocTest<AttemptCubit, AttemptState>(
    'failed attempt shows the error code message',
    build: () => cubit(scoring([attemptJson(status: 'failed', errorCode: 'ai_unavailable')])),
    act: (c) async {
      await c.startRecording();
      await c.stopRecording();
    },
    skip: 3,
    expect: () => [const AttemptFailed('Layanan penilaian sedang tidak tersedia. Coba lagi nanti.')],
  );

  blocTest<AttemptCubit, AttemptState>(
    'gives up after the poll limit',
    build: () => cubit(scoring([attemptJson()])),
    act: (c) async {
      await c.startRecording();
      await c.stopRecording();
    },
    skip: 3,
    expect: () => [const AttemptFailed(AttemptCubit.scoringTimeout)],
  );

  blocTest<AttemptCubit, AttemptState>(
    'permission denied does not start recording',
    setUp: () => recorder = FakeRecorder(permission: false),
    build: () => cubit(RouteAdapter({})),
    act: (c) => c.startRecording(),
    expect: () => [const AttemptFailed(AttemptCubit.permissionDenied)],
    verify: (_) => expect(recorder.starts, 0),
  );

  blocTest<AttemptCubit, AttemptState>(
    'upload rejection is shown',
    build: () => cubit(
      RouteAdapter({
        'POST /v1/pronunciation/attempts': (_) async =>
            jsonBody('{"status":422,"errors":[{"field":"audio","message":"Rekaman terlalu pendek"}]}', 422),
      }),
    ),
    act: (c) async {
      await c.startRecording();
      await c.stopRecording();
    },
    expect: () => [
      const AttemptRecording(Duration.zero),
      const AttemptUploading(),
      const AttemptFailed('Rekaman terlalu pendek'),
    ],
  );

  test('auto-stops at the maximum duration', () async {
    final c = cubit(
      scoring([attemptJson(status: 'done', scored: true)]),
      maxDuration: const Duration(milliseconds: 40),
    );
    await c.startRecording();
    await expectLater(c.stream, emitsThrough(isA<AttemptScored>()));
    await c.close();
    expect(recorder.disposed, isTrue);
  });

  test('closing while recording cancels the recorder', () async {
    final c = cubit(RouteAdapter({}));
    await c.startRecording();
    await c.close();
    expect(recorder.cancelled, isTrue);
  });

  test('attempt model maps failure codes to Indonesian messages', () {
    const base = Attempt(id: 'a', status: AttemptStatus.failed, targetText: 't', targetIpa: 'x');
    expect(base.errorMessage, 'Penilaian gagal. Coba lagi.');
  });

  test('a realtime attempt.updated ends the poll wait at once', () async {
    final realtime = FakeRealtimeClient();
    addTearDown(realtime.dispose);
    var polls = 0;
    final c = AttemptCubit(
      repository: PracticeRepository(
        dioWith(
          RouteAdapter({
            'POST /v1/pronunciation/attempts': (_) async => jsonBody(attemptJson(), 202),
            'GET /v1/pronunciation/attempts/a1': (_) async =>
                jsonBody(++polls == 1 ? attemptJson(status: 'done', scored: true) : attemptJson()),
          }),
        ),
      ),
      recorder: recorder,
      itemId: 'i1',
      pollInterval: const Duration(minutes: 1),
      events: realtime.events,
    );
    addTearDown(c.close);
    await c.startRecording();
    final stopping = c.stopRecording();
    await pumpEventQueue();
    expect(c.state, const AttemptScoring());
    realtime.emit(const AttemptUpdated(attemptId: 'other', status: 'done'));
    await pumpEventQueue();
    expect(polls, 0);
    realtime.emit(const AttemptUpdated(attemptId: 'a1', status: 'done', score: 75));
    await stopping;
    expect(c.state, isA<AttemptScored>());
    expect(polls, 1);
  });
}
