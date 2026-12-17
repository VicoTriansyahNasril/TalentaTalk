import 'package:flutter/widgets.dart';

/// Content never grows wider than this on tablets/landscape; it is centered instead.
const double kMaxContentWidth = 960;

/// Lists read best at this width on large screens.
const double kMaxListWidth = 720;

/// From this width the practice page shows the item and the result side by side.
const double kTwoPaneBreakpoint = 700;

/// Centers [child] horizontally with a maximum width.
class MaxWidth extends StatelessWidget {
  const MaxWidth({super.key, required this.maxWidth, required this.child});

  final double maxWidth;
  final Widget child;

  @override
  Widget build(BuildContext context) => Align(
    alignment: Alignment.topCenter,
    heightFactor: 1,
    child: ConstrainedBox(
      constraints: BoxConstraints(maxWidth: maxWidth),
      child: child,
    ),
  );
}
