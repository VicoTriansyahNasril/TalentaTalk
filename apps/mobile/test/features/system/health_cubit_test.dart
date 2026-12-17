import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';
import 'package:talentatalk_mobile/features/system/data/health_repository.dart';
import 'package:talentatalk_mobile/features/system/presentation/health_cubit.dart';

class _MockRepo extends Mock implements HealthRepository {}

void main() {
  late _MockRepo repo;
  setUp(() => repo = _MockRepo());

  blocTest<HealthCubit, HealthState>(
    'emits online with version when API answers',
    setUp: () => when(() => repo.fetch()).thenAnswer((_) async => const ApiHealth(status: 'ok', version: '0.1.0')),
    build: () => HealthCubit(repo),
    act: (cubit) => cubit.check(),
    expect: () => [const HealthChecking(), const HealthOnline('0.1.0')],
  );

  blocTest<HealthCubit, HealthState>(
    'emits offline when API fails',
    setUp: () => when(() => repo.fetch()).thenThrow(Exception('down')),
    build: () => HealthCubit(repo),
    act: (cubit) => cubit.check(),
    expect: () => [const HealthChecking(), const HealthOffline()],
  );
}
