import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:get/get.dart';
import 'package:get_storage/get_storage.dart';
import 'package:omnes_desktop/theme/desktop_theme.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  late Directory tempDir;

  setUpAll(() async {
    tempDir = await Directory.systemTemp.createTemp('omnes_theme_test_');
    const channel = MethodChannel('plugins.flutter.io/path_provider');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(channel, (MethodCall methodCall) async {
      return tempDir.path;
    });
    await GetStorage.init();
  });

  tearDownAll(() async {
    try {
      if (tempDir.existsSync()) {
        await tempDir.delete(recursive: true);
      }
    } catch (_) {
      // On Windows, GetStorage keeps the backing .gs file handle open until process exit.
    }
  });

  setUp(() async {
    await GetStorage().erase();
    Get.testMode = true;
    Get.reset();
  });

  test('defaults to dark mode when no theme is saved', () {
    final controller = DesktopThemeController();
    expect(controller.isDarkMode.value, isTrue);
    expect(controller.themeMode, ThemeMode.dark);
  });

  test('persists light mode and restores it on restart', () {
    final firstSession = DesktopThemeController();
    firstSession.toggleTheme();

    expect(firstSession.isDarkMode.value, isFalse);
    expect(firstSession.themeMode, ThemeMode.light);
    expect(GetStorage().read<String>(DesktopThemeController.storageKey), 'light');

    // Simulate app restart with a fresh controller instance
    final restartedSession = DesktopThemeController();
    expect(restartedSession.isDarkMode.value, isFalse);
    expect(restartedSession.themeMode, ThemeMode.light);
  });

  test('persists switching back to dark mode on restart', () {
    final session = DesktopThemeController();
    session.setDarkMode(false);
    session.setDarkMode(true);

    expect(GetStorage().read<String>(DesktopThemeController.storageKey), 'dark');

    final restartedSession = DesktopThemeController();
    expect(restartedSession.isDarkMode.value, isTrue);
    expect(restartedSession.themeMode, ThemeMode.dark);
  });
}
