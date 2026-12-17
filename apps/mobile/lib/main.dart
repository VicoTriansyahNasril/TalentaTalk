import 'package:flutter/material.dart';

import 'app/app.dart';
import 'core/auth/session.dart';
import 'core/network/api_client.dart';
import 'core/realtime/realtime_client.dart';
import 'core/storage/token_storage.dart';
import 'features/auth/data/auth_repository.dart';
import 'features/conversation/data/conversation_repository.dart';
import 'features/profile/data/progress_repository.dart';
import 'features/exams/data/exam_repository.dart';
import 'features/practice/data/practice_repository.dart';
import 'features/system/data/health_repository.dart';

void main() {
  final plain = createApiClient();
  final session = Session(authDio: plain, storage: TokenStorage());
  final authed = createAuthedClient(session);
  runApp(
    TalentaTalkApp(
      healthRepository: HealthRepository(plain),
      authRepository: AuthRepository(authDio: plain, session: session),
      practiceRepository: PracticeRepository(authed),
      examRepository: ExamRepository(authed),
      conversationRepository: ConversationRepository(authed),
      progressRepository: ProgressRepository(authed),
      realtimeClient: SocketRealtimeClient(session: session),
    ),
  );
}
