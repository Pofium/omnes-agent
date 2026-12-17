// Canonical test keys shared between Flutter Desktop, Flutter Web, and omnesagent-test-mcp.

import 'package:flutter/foundation.dart';

/// Stable `ValueKey<String>` identifiers for E2E automation and layout inspection.
abstract final class OmnesTestKeys {
  // Root & shell
  static const rootBoundary = ValueKey<String>('omnes.root');
  static const themeToggleBtn = ValueKey<String>('omnes.titlebar.theme_toggle');
  static const settingsOpenBtn = ValueKey<String>('omnes.sidebar.settings_btn');
  static const newSessionBtn = ValueKey<String>('omnes.sidebar.new_session_btn');

  // Composer controls
  static const composerInput = ValueKey<String>('omnes.composer.input');
  static const composerSendBtn = ValueKey<String>('omnes.composer.send_btn');
  static const composerAddBtn = ValueKey<String>('omnes.composer.add_btn');
  static const composerPermissionBtn = ValueKey<String>('omnes.composer.permission_btn');
  static const composerProviderBtn = ValueKey<String>('omnes.composer.provider_btn');
  static const composerModelBtn = ValueKey<String>('omnes.composer.model_btn');
  static const composerThoughtBtn = ValueKey<String>('omnes.composer.thought_btn');

  // Interactive banners (Wave 10)
  static const approvalBanner = ValueKey<String>('omnes.chat.approval_banner');
  static const approvalApproveBtn = ValueKey<String>('omnes.chat.approval_approve_btn');
  static const approvalDenyBtn = ValueKey<String>('omnes.chat.approval_deny_btn');
  static const askUserBanner = ValueKey<String>('omnes.chat.ask_user_banner');
  static const askUserDismissBtn = ValueKey<String>('omnes.chat.ask_user_dismiss_btn');

  // Settings dialog
  static const settingsDialog = ValueKey<String>('omnes.settings.dialog');
  static const settingsAppearanceTab = ValueKey<String>('omnes.settings.tab.appearance');
  static const settingsDarkThemeBtn = ValueKey<String>('omnes.settings.theme.dark_btn');
  static const settingsLightThemeBtn = ValueKey<String>('omnes.settings.theme.light_btn');

  /// All registered key strings for validation and discovery.
  static const List<String> allKeyNames = <String>[
    'omnes.root',
    'omnes.titlebar.theme_toggle',
    'omnes.sidebar.settings_btn',
    'omnes.sidebar.new_session_btn',
    'omnes.composer.input',
    'omnes.composer.send_btn',
    'omnes.composer.add_btn',
    'omnes.composer.permission_btn',
    'omnes.composer.provider_btn',
    'omnes.composer.model_btn',
    'omnes.composer.thought_btn',
    'omnes.chat.approval_banner',
    'omnes.chat.approval_approve_btn',
    'omnes.chat.approval_deny_btn',
    'omnes.chat.ask_user_banner',
    'omnes.chat.ask_user_dismiss_btn',
    'omnes.settings.dialog',
    'omnes.settings.tab.appearance',
    'omnes.settings.theme.dark_btn',
    'omnes.settings.theme.light_btn',
  ];
}
