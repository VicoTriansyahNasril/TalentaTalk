# apps/mobile

Aplikasi talenta TalentaTalk (Flutter, BLoC, go_router, dio).

- `flutter pub get` lalu `flutter run --dart-define=API_URL=http://10.0.2.2:8200` (emulator Android) atau `http://localhost:8200` (simulator iOS)
- `flutter analyze`, `flutter test`
- Struktur: `lib/app` (router, tema), `lib/core` (config, network, storage), `lib/features/<fitur>/{data,presentation}`
