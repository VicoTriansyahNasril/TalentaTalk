import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';
import 'package:talentatalk_mobile/app/app.dart';
import 'package:talentatalk_mobile/core/auth/session.dart';
import 'package:talentatalk_mobile/features/auth/data/auth_repository.dart';
import 'package:talentatalk_mobile/features/conversation/data/conversation_repository.dart';
import 'package:talentatalk_mobile/features/exams/data/exam_repository.dart';
import 'package:talentatalk_mobile/features/profile/data/progress_repository.dart';
import 'package:talentatalk_mobile/features/practice/data/practice_repository.dart';
import 'package:talentatalk_mobile/features/system/data/health_repository.dart';

import 'features/exams/support.dart' show placementJson;
import 'support/fakes.dart';
import 'support/realtime.dart';

class _MockRepo extends Mock implements HealthRepository {}

void main() {
  late _MockRepo health;
  setUp(() {
    health = _MockRepo();
    when(() => health.fetch()).thenAnswer((_) async => const ApiHealth(status: 'ok', version: '0.1.0'));
  });

  AuthRepository authWith(RouteAdapter adapter, MemoryTokenStorage storage) {
    final dio = dioWith(adapter);
    return AuthRepository(
      authDio: dio,
      session: Session(authDio: dio, storage: storage),
    );
  }

  testWidgets('without a session the app opens on login', (tester) async {
    await tester.pumpWidget(
      TalentaTalkApp(
        healthRepository: health,
        authRepository: authWith(RouteAdapter({}), MemoryTokenStorage()),
        practiceRepository: PracticeRepository(dioWith(RouteAdapter({}))),
        examRepository: ExamRepository(dioWith(RouteAdapter({}))),
        conversationRepository: ConversationRepository(dioWith(RouteAdapter({}))),
        progressRepository: ProgressRepository(dioWith(RouteAdapter({}))),
      ),
    );
    await tester.pumpAndSettle();
    expect(find.widgetWithText(FilledButton, 'Masuk'), findsOneWidget);
  });

  testWidgets('login leads home with greeting and opens realtime; logout returns to login', (tester) async {
    final storage = MemoryTokenStorage();
    final realtime = FakeRealtimeClient();
    addTearDown(realtime.dispose);
    final adapter = RouteAdapter({
      'POST /v1/auth/login': (_) async => jsonBody(tokenJson()),
      'POST /v1/auth/logout': (_) async => jsonBody('', 204),
    });
    await tester.pumpWidget(
      TalentaTalkApp(
        healthRepository: health,
        authRepository: authWith(adapter, storage),
        practiceRepository: PracticeRepository(dioWith(adapter)),
        examRepository: ExamRepository(dioWith(adapter)),
        conversationRepository: ConversationRepository(dioWith(adapter)),
        progressRepository: ProgressRepository(dioWith(adapter)),
        realtimeClient: realtime,
      ),
    );
    await tester.pumpAndSettle();
    expect(realtime.connects, 0);

    await tester.enterText(find.widgetWithText(TextFormField, 'Email'), 'sari@example.com');
    await tester.enterText(find.widgetWithText(TextFormField, 'Kata sandi'), 'rahasia123');
    await tester.tap(find.widgetWithText(FilledButton, 'Masuk'));
    await tester.pumpAndSettle();

    expect(find.text('Halo, Sari'), findsOneWidget);
    expect(find.text('API online · v0.1.0'), findsOneWidget);
    expect(realtime.connects, 1);

    final before = realtime.disconnects;
    await tester.tap(find.text('Keluar'));
    await tester.pumpAndSettle();
    expect(find.widgetWithText(FilledButton, 'Masuk'), findsOneWidget);
    expect(storage.token, isNull);
    expect(realtime.disconnects, greaterThan(before));
  });

  testWidgets('first login opens onboarding; skipping returns home with the level', (tester) async {
    var skipped = false;
    final adapter = RouteAdapter({
      'POST /v1/auth/login': (_) async => jsonBody(tokenJson()),
      'GET /v1/placement': (_) async =>
          jsonBody(skipped ? placementJson(status: 'skipped', level: 'beginner') : placementJson()),
      'POST /v1/placement/skip': (_) async {
        skipped = true;
        return jsonBody(placementJson(status: 'skipped', level: 'beginner'));
      },
    });
    await tester.pumpWidget(
      TalentaTalkApp(
        healthRepository: health,
        authRepository: authWith(adapter, MemoryTokenStorage()),
        practiceRepository: PracticeRepository(dioWith(adapter)),
        examRepository: ExamRepository(dioWith(adapter)),
        conversationRepository: ConversationRepository(dioWith(adapter)),
        progressRepository: ProgressRepository(dioWith(adapter)),
      ),
    );
    await tester.pumpAndSettle();
    await tester.enterText(find.widgetWithText(TextFormField, 'Email'), 'sari@example.com');
    await tester.enterText(find.widgetWithText(TextFormField, 'Kata sandi'), 'rahasia123');
    await tester.tap(find.widgetWithText(FilledButton, 'Masuk'));
    await tester.pumpAndSettle();

    expect(find.text('Mulai dengan pre-test'), findsOneWidget);
    await tester.tap(find.text('Lewati dulu'));
    await tester.pumpAndSettle();
    expect(find.text('Halo, Sari'), findsOneWidget);
    expect(find.text('Level awal: Pemula'), findsOneWidget);
    expect(find.text('Ikuti pre-test'), findsOneWidget);
  });
}
