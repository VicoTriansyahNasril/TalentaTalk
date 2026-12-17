import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';
import 'package:talentatalk_mobile/app/app.dart';
import 'package:talentatalk_mobile/features/system/data/health_repository.dart';

class _MockRepo extends Mock implements HealthRepository {}

void main() {
  testWidgets('home shows API status from health check', (tester) async {
    final repo = _MockRepo();
    when(() => repo.fetch()).thenAnswer((_) async => const ApiHealth(status: 'ok', version: '0.1.0'));

    await tester.pumpWidget(TalentaTalkApp(healthRepository: repo));
    await tester.pumpAndSettle();

    expect(find.text('TalentaTalk'), findsOneWidget);
    expect(find.text('API online · v0.1.0'), findsOneWidget);
  });
}
