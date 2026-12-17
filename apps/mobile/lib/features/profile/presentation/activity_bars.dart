import 'dart:math' as math;

import 'package:flutter/material.dart';

import '../data/models.dart';

/// Activity per day (oldest first) as small bars, with one semantic summary for screen readers.
class ActivityBars extends StatelessWidget {
  const ActivityBars({super.key, required this.days, this.height = 72});

  final List<DailyCount> days;
  final double height;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final text = Theme.of(context).textTheme;
    final max = math.max(1, days.fold<int>(0, (m, d) => math.max(m, d.count)));
    final total = days.fold<int>(0, (s, d) => s + d.count);
    return Semantics(
      label: '$total aktivitas dalam ${days.length} hari terakhir',
      excludeSemantics: true,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 4,
        children: [
          SizedBox(
            height: height,
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.end,
              children: [
                for (final d in days)
                  Expanded(
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 1.5),
                      child: Tooltip(
                        message: '${d.date.day}/${d.date.month}: ${d.count} aktivitas',
                        child: Container(
                          key: Key('activity-${d.date.toIso8601String().substring(0, 10)}'),
                          // Empty days keep a thin baseline mark so the time axis stays readable.
                          height: d.count == 0 ? 2 : math.max(4, height * d.count / max),
                          decoration: BoxDecoration(
                            color: d.count == 0 ? scheme.outlineVariant : scheme.primary,
                            borderRadius: const BorderRadius.vertical(top: Radius.circular(3)),
                          ),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
          Row(
            spacing: 8,
            children: [
              Expanded(
                child: Text(
                  days.isEmpty ? '' : '${days.first.date.day}/${days.first.date.month}',
                  style: text.labelSmall,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              Flexible(
                child: Text('Hari ini', style: text.labelSmall, overflow: TextOverflow.ellipsis),
              ),
            ],
          ),
        ],
      ),
    );
  }
}
