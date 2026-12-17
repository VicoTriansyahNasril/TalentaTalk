/// Compile-time configuration. Override with
/// `flutter run --dart-define=API_URL=http://10.0.2.2:8200` (Android emulator).
abstract final class Env {
  static const apiUrl = String.fromEnvironment('API_URL', defaultValue: 'http://localhost:8200');
}
