import 'package:flutter/material.dart';

import 'app/app.dart';
import 'core/network/api_client.dart';
import 'features/system/data/health_repository.dart';

void main() {
  runApp(TalentaTalkApp(healthRepository: HealthRepository(createApiClient())));
}
