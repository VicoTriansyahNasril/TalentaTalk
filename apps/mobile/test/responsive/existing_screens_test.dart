// Safe-area and responsive audit of the M1/M2 screens: login, splash and home.
import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';
import 'package:talentatalk_mobile/app/splash_page.dart';
import 'package:talentatalk_mobile/core/auth/session.dart';
import 'package:talentatalk_mobile/features/auth/data/auth_repository.dart';
import 'package:talentatalk_mobile/features/auth/data/models.dart';
import 'package:talentatalk_mobile/features/auth/presentation/auth_bloc.dart';
import 'package:talentatalk_mobile/features/auth/presentation/login_page.dart';
import 'package:talentatalk_mobile/features/exams/data/exam_repository.dart';
import 'package:talentatalk_mobile/features/home/presentation/home_page.dart';
import 'package:talentatalk_mobile/features/system/presentation/health_cubit.dart';

import '../support/devices.dart';
import '../features/exams/support.dart' show placementJson;
import '../support/fakes.dart';

class _MockAuth extends MockBloc<AuthEvent, AuthState> implements AuthBloc {}

class _MockHealth extends MockCubit<HealthState> implements HealthCubit {}

const user = AuthUser(
  id: 'u1',
  name: 'Sari Wulandari Kusumaningrum',
  email: 'sari@example.com',
  role: 'talent',
  organizationName: 'PT Contoh Organisasi Dengan Nama Panjang',
);

Widget app(Widget home, double scale, {AuthBloc? auth, HealthCubit? health}) {
  final authBloc = auth ?? _MockAuth();
  if (auth == null) whenListen(authBloc, const Stream<AuthState>.empty(), initialState: const Authenticated(user));
  final healthCubit = health ?? _MockHealth();
  if (health == null) {
    whenListen(healthCubit, const Stream<HealthState>.empty(), initialState: const HealthOnline('0.1.0-beta.12'));
  }
  final exams = ExamRepository(
    dioWith(
      RouteAdapter({
        'GET /v1/placement': (_) async =>
            jsonBody(placementJson(status: 'completed', level: 'intermediate', score: 72)),
      }),
    ),
  );
  return RepositoryProvider.value(
    value: exams,
    child: MultiBlocProvider(
      providers: [
        BlocProvider<AuthBloc>.value(value: authBloc),
        BlocProvider<HealthCubit>.value(value: healthCubit),
      ],
      child: MaterialApp(builder: textScaleBuilder(scale), home: home),
    ),
  );
}

AuthBloc realAuth() {
  final dio = dioWith(RouteAdapter({}));
  return AuthBloc(
    AuthRepository(
      authDio: dio,
      session: Session(authDio: dio, storage: MemoryTokenStorage()),
    ),
  );
}

void main() {
  setUpAll(() => registerFallbackValue(const AuthStarted()));

  group('login', () {
    forEachDeviceAndScale('fits, keeps the button in the safe area', (tester, device, scale) async {
      await useDevice(tester, device);
      final auth = realAuth();
      addTearDown(auth.close);
      await tester.pumpWidget(app(const LoginPage(), scale, auth: auth));
      expect(tester.takeException(), isNull);
      final button = find.widgetWithText(FilledButton, 'Masuk');
      await tester.ensureVisible(button);
      await tester.pumpAndSettle();
      expectWithinSafeArea(tester, button, device);
    });

    forEachDeviceAndScale('scrolls with the keyboard open', (tester, device, scale) async {
      // Roughly the on-screen keyboard height: about 40 % of a portrait screen, half in landscape.
      final keyboard = device.$1.height * (device.$1.height > device.$1.width ? 0.4 : 0.5);
      await useDevice(tester, device, keyboard: keyboard);
      final auth = realAuth();
      addTearDown(auth.close);
      await tester.pumpWidget(app(const LoginPage(), scale, auth: auth));
      await tester.showKeyboard(find.widgetWithText(TextFormField, 'Email'));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      final button = find.widgetWithText(FilledButton, 'Masuk');
      await tester.ensureVisible(button);
      await tester.pumpAndSettle();
      expectWithinSafeArea(tester, button, device, keyboard: keyboard);
    }, on: {'small phone 320x568': smallPhone, 'phone landscape': phoneLandscape, 'notched phone': notchedPhone});

    testWidgets('form width is capped on tablets', (tester) async {
      await useDevice(tester, tabletLandscape);
      final auth = realAuth();
      addTearDown(auth.close);
      await tester.pumpWidget(app(const LoginPage(), 1, auth: auth));
      expect(tester.getSize(find.byType(Form)).width, lessThanOrEqualTo(420));
    });
  });

  group('splash', () {
    forEachDeviceAndScale('shows a centered indicator and label', (tester, device, scale) async {
      await useDevice(tester, device);
      await tester.pumpWidget(app(const SplashPage(), scale));
      expect(tester.takeException(), isNull);
      expect(find.text('Memuat sesi…'), findsOneWidget);
      expectWithinSafeArea(tester, find.byType(CircularProgressIndicator), device);
    });
  });

  group('home', () {
    forEachDeviceAndScale('fits with long names and keeps actions in the safe area', (tester, device, scale) async {
      await useDevice(tester, device);
      await tester.pumpWidget(app(const HomePage(), scale));
      await tester.pumpAndSettle();
      expect(tester.takeException(), isNull);
      expect(find.text('Level awal: Menengah'), findsOneWidget);
      final practice = find.text('Latihan pengucapan');
      await tester.ensureVisible(practice);
      await tester.pumpAndSettle();
      expectWithinSafeArea(tester, practice, device);
      expectWithinSafeArea(tester, find.text('Keluar'), device);
    });

    testWidgets('content width is capped on wide screens', (tester) async {
      await useDevice(tester, (const Size(1366, 1024), EdgeInsets.zero));
      await tester.pumpWidget(app(const HomePage(), 1));
      await tester.pumpAndSettle();
      final greeting = tester.getRect(find.byKey(const Key('home-content')));
      expect(greeting.width, lessThanOrEqualTo(960));
    });
  });
}
