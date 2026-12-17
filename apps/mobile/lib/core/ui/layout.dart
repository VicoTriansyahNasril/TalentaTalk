import 'package:flutter/widgets.dart';

/// Content never grows wider than this on tablets/landscape; it is centered instead.
const double kMaxContentWidth = 960;

/// Lists read best at this width on large screens.
const double kMaxListWidth = 720;

/// Forms (login) stay narrow.
const double kMaxFormWidth = 420;

/// From this width pages show two panes / two columns side by side.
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

/// Lays [children] out in two columns from [kTwoPaneBreakpoint], else in one; rows keep the
/// height of their tallest child. Very large text (scale > 1.5) always gets one column, so cards
/// stay shorter than the screen.
class ResponsiveColumns extends StatelessWidget {
  const ResponsiveColumns({super.key, required this.children, this.spacing = 16});

  final List<Widget> children;
  final double spacing;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final largeText = MediaQuery.textScalerOf(context).scale(10) > 15;
      if (box.maxWidth < kTwoPaneBreakpoint || largeText) {
        return Column(crossAxisAlignment: CrossAxisAlignment.stretch, spacing: spacing, children: children);
      }
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: spacing,
        children: [
          for (var i = 0; i < children.length; i += 2)
            IntrinsicHeight(
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: spacing,
                children: [
                  Expanded(child: children[i]),
                  Expanded(child: i + 1 < children.length ? children[i + 1] : const SizedBox.shrink()),
                ],
              ),
            ),
        ],
      );
    },
  );
}
