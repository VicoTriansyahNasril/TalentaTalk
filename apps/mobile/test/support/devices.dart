import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

/// Logical screen size and safe-area padding (notch/Dynamic Island, home indicator, gesture bar).
typedef Device = (Size, EdgeInsets);

const Device smallPhone = (Size(320, 568), EdgeInsets.zero);
const Device notchedPhone = (Size(390, 844), EdgeInsets.only(top: 59, bottom: 34));
const Device phoneLandscape = (Size(844, 390), EdgeInsets.only(left: 59, right: 59, bottom: 21));
const Device tabletPortrait = (Size(768, 1024), EdgeInsets.only(top: 24, bottom: 20));
const Device tabletLandscape = (Size(1024, 768), EdgeInsets.only(left: 44, right: 44, bottom: 21));

/// Every device the responsive tests cover, by name.
const Map<String, Device> devices = {
  'small phone 320x568': smallPhone,
  'notched phone': notchedPhone,
  'phone landscape': phoneLandscape,
  'tablet portrait': tabletPortrait,
  'tablet landscape': tabletLandscape,
};

const textScales = [1.0, 1.3, 2.0];

/// Applies [device] to the test view; [keyboard] simulates an open on-screen keyboard.
Future<void> useDevice(WidgetTester tester, Device device, {double keyboard = 0}) async {
  final (size, padding) = device;
  final insets = FakeViewPadding(left: padding.left, top: padding.top, right: padding.right, bottom: padding.bottom);
  tester.view
    ..devicePixelRatio = 1
    ..physicalSize = size
    ..padding = insets
    ..viewPadding = insets
    ..viewInsets = FakeViewPadding(bottom: keyboard);
  addTearDown(tester.view.reset);
}

/// `MaterialApp.builder` that applies a text scale (the platform setting in tests).
TransitionBuilder textScaleBuilder(double scale) =>
    (context, child) => MediaQuery(
      data: MediaQuery.of(context).copyWith(textScaler: TextScaler.linear(scale)),
      child: child!,
    );

/// [finder]'s widget lies fully inside the safe area of [device] (and above [keyboard]).
void expectWithinSafeArea(WidgetTester tester, Finder finder, Device device, {double keyboard = 0}) {
  final (size, padding) = device;
  final rect = tester.getRect(finder);
  final bottomLimit = size.height - (keyboard > padding.bottom ? keyboard : padding.bottom);
  expect(rect.top, greaterThanOrEqualTo(padding.top - 0.01), reason: 'under the status bar / notch');
  expect(rect.bottom, lessThanOrEqualTo(bottomLimit + 0.01), reason: 'under the home indicator or keyboard');
  expect(rect.left, greaterThanOrEqualTo(padding.left - 0.01), reason: 'under a landscape notch');
  expect(rect.right, lessThanOrEqualTo(size.width - padding.right + 0.01), reason: 'under a landscape notch');
}

/// Runs [body] for every device × text scale combination as separate tests.
void forEachDeviceAndScale(
  String description,
  Future<void> Function(WidgetTester tester, Device device, double scale) body, {
  Map<String, Device> on = devices,
  List<double> scales = textScales,
}) {
  for (final MapEntry(key: name, value: device) in on.entries) {
    for (final scale in scales) {
      testWidgets('$description · $name · text ×$scale', (tester) => body(tester, device, scale));
    }
  }
}
