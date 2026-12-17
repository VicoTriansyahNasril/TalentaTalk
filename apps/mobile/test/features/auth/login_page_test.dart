import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:talentatalk_mobile/core/auth/session.dart';
import 'package:talentatalk_mobile/features/auth/data/auth_repository.dart';
import 'package:talentatalk_mobile/features/auth/presentation/auth_bloc.dart';
import 'package:talentatalk_mobile/features/auth/presentation/login_page.dart';

import '../../support/fakes.dart';

void main() {
  testWidgets('validates fields and shows server error', (tester) async {
    final adapter = RouteAdapter({'POST /v1/auth/login': (_) async => jsonBody('{"status":401}', 401)});
    final dio = dioWith(adapter);
    final bloc = AuthBloc(
      AuthRepository(
        authDio: dio,
        session: Session(authDio: dio, storage: MemoryTokenStorage()),
      ),
    );
    addTearDown(bloc.close);

    await tester.pumpWidget(
      MaterialApp(
        home: BlocProvider.value(value: bloc, child: const LoginPage()),
      ),
    );
    await tester.tap(find.widgetWithText(FilledButton, 'Masuk'));
    await tester.pump();
    expect(find.text('Masukkan email yang valid'), findsOneWidget);
    expect(find.text('Kata sandi wajib diisi'), findsOneWidget);
    expect(adapter.calls, isEmpty);

    await tester.enterText(find.widgetWithText(TextFormField, 'Email'), 'sari@example.com');
    await tester.enterText(find.widgetWithText(TextFormField, 'Kata sandi'), 'salah123');
    await tester.tap(find.widgetWithText(FilledButton, 'Masuk'));
    await tester.pumpAndSettle();
    expect(find.text(AuthMessages.invalid), findsOneWidget);
  });
}
