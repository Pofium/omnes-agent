// OmnesAgent ADE Task Workspace View matching authentic Windows ADE layout (Screenshot 2).
// Features Git Tools status card popover, bottom terminal toggle, multi-project breadcrumbs,
// git diff chips, and localized Russian assistant prompts.

import 'dart:io';

import 'package:desktop_drop/desktop_drop.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:font_awesome_flutter/font_awesome_flutter.dart';
import 'package:get/get.dart';
import 'package:omnes_shared/omnes_shared.dart';
import 'package:path/path.dart' as p;

import '../../theme/desktop_theme.dart';
import '../../utils/desktop_backend_manager.dart';
import '../../utils/desktop_i18n.dart';
import '../../utils/project_scaffolding.dart';
import '../../widgets/desktop_sidebar.dart';
import '../../widgets/interactive_question_card.dart';
import 'task_workspace_controller.dart';
import 'turn_rail.dart';

class DesktopTaskWorkspaceView extends StatefulWidget {
  final DesktopTaskWorkspaceController controller;
  final VoidCallback? onToggleTools;
  final VoidCallback? onToggleTerminal;
  final VoidCallback? onOpenSettings;
  final VoidCallback? onOpenCanvas;
  final void Function(String? text)? onBranchSideChat;
  final VoidCallback? onReviewChanges;
  final VoidCallback? onOpenTrajectory;
  final bool isToolsOpen;
  final bool isSidebarVisible;
  final VoidCallback? onToggleSidebar;

  const DesktopTaskWorkspaceView({
    super.key,
    required this.controller,
    this.onToggleTools,
    this.onToggleTerminal,
    this.onOpenSettings,
    this.onOpenCanvas,
    this.onBranchSideChat,
    this.onReviewChanges,
    this.onOpenTrajectory,
    this.isToolsOpen = false,
    this.isSidebarVisible = true,
    this.onToggleSidebar,
  });

  @override
  State<DesktopTaskWorkspaceView> createState() => _DesktopTaskWorkspaceViewState();
}

class _DesktopTaskWorkspaceViewState extends State<DesktopTaskWorkspaceView> {
  bool isBannerDismissed = false;
  bool isGitToolsOpen = false;
  bool isTaskBarOpen = false;
  bool isDropHovering = false;
  final TextEditingController _bottomTerminalInput = TextEditingController();
  final ScrollController _bottomTerminalScroll = ScrollController();

  // Turn rail («палочки» слева от чата): ключ на каждом сообщении
  // пользователя для прыжка и трекинга активного хода.
  final Map<int, GlobalKey> _turnKeys = {};
  int _activeTurnOrdinal = 0;

  @override
  void dispose() {
    _bottomTerminalInput.dispose();
    _bottomTerminalScroll.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Obx(() {
      final _ = DesktopI18n.currentLanguage.value;
      final hasMessages = widget.controller.messages.isNotEmpty;

      return Container(
        color: DesktopTheme.bgCanvas,
        child: Stack(
          children: [
            Column(
              children: [
                // 1. Top Navigation Bar
                _buildTopNavBar(hasMessages),

                // Gateway connection status banner / loader
                _buildGatewayStatusBar(),

                // 1.1 Project & Branch Sub-Header with Git Changes (Shown if session is in project)
                _buildProjectContextBar(),

                // 2. Main Body: Either Empty State (New Task) or Chat Timeline
                Expanded(
                  child: hasMessages
                      ? _buildChatTimeline()
                      : _buildNewTaskWelcomeScreen(),
                ),

                // 3. Bottom Floating Composer when messages exist (staying ABOVE terminal!)
                if (hasMessages)
                  _buildBottomFloatingComposer(),

                // 4. Bottom Terminal (docked at the very bottom UNDER prompt!)
                if (hasMessages && widget.controller.isTerminalOpen.value)
                  _buildBottomTerminal(),
              ],
            ),

            // Backdrop dismiss for Git Tools and TaskBar
            if (isGitToolsOpen || isTaskBarOpen)
              Positioned.fill(
                child: GestureDetector(
                  behavior: HitTestBehavior.translucent,
                  onTap: () => setState(() {
                    isGitToolsOpen = false;
                    isTaskBarOpen = false;
                  }),
                ),
              ),

            // Floating Git Tools Popover Card (aligned under Changes badge)
            if (isGitToolsOpen)
              Positioned(
                top: 78,
                right: 124,
                width: 360,
                child: _buildGitToolsCard(),
              ),

            // Floating TaskBar Popover Card
            if (isTaskBarOpen)
              _buildTaskBarDropdown(),
          ],
        ),
      );
    });
  }

  // ==========================================
  // PROJECT CONTEXT SUB-HEADER UNDER TABS
  // ==========================================
  // ==========================================
  // GIT BRANCH PICKER DIALOG
  // ==========================================
  void _showBranchPicker(BuildContext context) {
    showDialog(
      context: context,
      builder: (ctx) {
        final branches = widget.controller.availableBranches;
        final curBranch = widget.controller.activeBranch.value ?? 'main';
        final newBranchCtrl = TextEditingController();

        return AlertDialog(
          backgroundColor: DesktopTheme.bgSurface,
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(12),
            side: BorderSide(color: DesktopTheme.borderSubtle, width: 1),
          ),
          title: Row(
            children: const [
              Icon(FontAwesomeIcons.codeBranch, size: 14, color: DesktopTheme.accentBrand),
              SizedBox(width: 8),
              Text(
                'Ветки репозитория (Git)',
                style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: Colors.white),
              ),
            ],
          ),
          content: SizedBox(
            width: 380,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Text(
                  'Выберите ветку для переключения:',
                  style: TextStyle(fontSize: 12, color: Color(0xFF94A3B8)),
                ),
                const SizedBox(height: 10),
                Container(
                  constraints: const BoxConstraints(maxHeight: 200),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: ListView.separated(
                    shrinkWrap: true,
                    itemCount: branches.isNotEmpty ? branches.length : 1,
                    separatorBuilder: (_, __) => Divider(height: 1, color: DesktopTheme.borderSubtle),
                    itemBuilder: (ctx, i) {
                      final b = branches.isNotEmpty ? branches[i] : curBranch;
                      final isSelected = b == curBranch;
                      return InkWell(
                        onTap: () async {
                          Navigator.pop(ctx);
                          if (!isSelected) {
                            await widget.controller.switchGitBranch(b);
                          }
                        },
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                          child: Row(
                            children: [
                              Icon(
                                FontAwesomeIcons.codeBranch,
                                size: 12,
                                color: isSelected ? DesktopTheme.accentBrand : const Color(0xFF64748B),
                              ),
                              const SizedBox(width: 10),
                              Expanded(
                                child: Text(
                                  b,
                                  style: TextStyle(
                                    fontSize: 12,
                                    fontFamily: 'Consolas',
                                    fontWeight: isSelected ? FontWeight.bold : FontWeight.normal,
                                    color: isSelected ? Colors.white : const Color(0xFFCBD5E1),
                                  ),
                                ),
                              ),
                              if (isSelected)
                                const Icon(Icons.check, size: 14, color: DesktopTheme.accentBrand),
                            ],
                          ),
                        ),
                      );
                    },
                  ),
                ),
                const SizedBox(height: 14),
                Row(
                  children: [
                    Expanded(
                      child: TextField(
                        controller: newBranchCtrl,
                        style: const TextStyle(fontSize: 12, fontFamily: 'Consolas', color: Colors.white),
                        decoration: InputDecoration(
                          hintText: 'Имя новой ветки...',
                          hintStyle: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
                          isDense: true,
                          contentPadding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                          fillColor: DesktopTheme.bgSurfaceElevated,
                          filled: true,
                          border: OutlineInputBorder(
                            borderRadius: BorderRadius.circular(6),
                            borderSide: BorderSide(color: DesktopTheme.borderSubtle),
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 8),
                    ElevatedButton(
                      onPressed: () async {
                        final name = newBranchCtrl.text.trim();
                        if (name.isNotEmpty) {
                          Navigator.pop(ctx);
                          await widget.controller.createNewGitBranch(name);
                        }
                      },
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentBrand.withOpacity(0.18),
                        foregroundColor: DesktopTheme.accentBrand,
                        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                        shape: RoundedRectangleBorder(
                          borderRadius: BorderRadius.circular(6),
                          side: const BorderSide(color: DesktopTheme.accentBrand, width: 0.8),
                        ),
                      ),
                      child: const Text('Создать', style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold)),
                    ),
                  ],
                ),
              ],
            ),
          ),
          actions: [
            TextButton(
              onPressed: () => Navigator.pop(ctx),
              child: const Text('Закрыть', style: TextStyle(color: Color(0xFF94A3B8))),
            ),
          ],
        );
      },
    );
  }

  // ==========================================
  // DEDICATED TASKBAR DROPDOWN PANEL
  // ==========================================
  Widget _buildTaskBarDropdown() {
    final hasProj = widget.controller.activeProject.value != null && widget.controller.activeProject.value!.isNotEmpty;
    final topOffset = hasProj ? 78.0 : 44.0;

    return Positioned(
      top: topOffset,
      right: 14,
      width: 380,
      child: Material(
        color: Colors.transparent,
        child: Container(
          padding: const EdgeInsets.all(14),
          decoration: BoxDecoration(
            color: const Color(0xFF16181D),
            borderRadius: BorderRadius.circular(10),
            border: Border.all(color: const Color(0xFF282D37), width: 1.0),
            boxShadow: [
              BoxShadow(
                color: Colors.black.withOpacity(DesktopTheme.isDark ? 0.55 : 0.2),
                blurRadius: 18,
                offset: const Offset(0, 8),
              ),
            ],
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  const Icon(Icons.checklist_rounded, size: 16, color: Color(0xFF94A3B8)),
                  const SizedBox(width: 8),
                  const Text(
                    'Todo',
                    style: TextStyle(
                      fontSize: 13,
                      fontWeight: FontWeight.w700,
                      color: Color(0xFFCBD5E1),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Text(
                    'Таск-бар сессии',
                    style: TextStyle(fontSize: 11.5, color: DesktopTheme.textMuted),
                  ),
                  const Spacer(),
                  Obx(() {
                    final steps = widget.controller.runTimelineSteps;
                    final doneCount = steps.where((s) => s['status'] == 'done' || s['status'] == 'completed').length;
                    final totalCount = steps.isNotEmpty ? steps.length : (widget.controller.isRunning.value ? 4 : 0);
                    return Container(
                      padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
                      decoration: BoxDecoration(
                        color: const Color(0xFF1E222B),
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(color: const Color(0xFF333A48), width: 0.8),
                      ),
                      child: Text(
                        '$doneCount/$totalCount',
                        style: const TextStyle(
                          fontSize: 11,
                          fontFamily: 'Consolas',
                          fontWeight: FontWeight.bold,
                          color: Color(0xFF64748B),
                        ),
                      ),
                    );
                  }),
                  const SizedBox(width: 8),
                  InkWell(
                    onTap: () => setState(() => isTaskBarOpen = false),
                    borderRadius: BorderRadius.circular(4),
                    child: Padding(
                      padding: const EdgeInsets.all(2),
                      child: Icon(Icons.close, size: 14, color: DesktopTheme.textMuted),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 12),
              Obx(() {
                final steps = widget.controller.runTimelineSteps;
                if (steps.isEmpty) {
                  return Container(
                    padding: const EdgeInsets.symmetric(vertical: 20, horizontal: 12),
                    alignment: Alignment.center,
                    child: Text(
                      'Шаги и задачи агента формируются динамически при запуске промпта',
                      textAlign: TextAlign.center,
                      style: TextStyle(fontSize: 11.5, color: DesktopTheme.textMuted),
                    ),
                  );
                }
                return ListView.separated(
                  shrinkWrap: true,
                  physics: const NeverScrollableScrollPhysics(),
                  itemCount: steps.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 4),
                  itemBuilder: (ctx, i) {
                    final s = steps[i];
                    final title = s['title']?.toString() ?? s['step']?.toString() ?? s['name']?.toString() ?? 'Шаг ${i + 1}';
                    final status = s['status']?.toString() ?? 'pending';
                    final isDone = status == 'done' || status == 'completed';
                    final isRunning = status == 'running';

                    return Padding(
                      padding: const EdgeInsets.symmetric(vertical: 3.5),
                      child: Row(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          if (isDone) ...[
                            const Padding(
                              padding: EdgeInsets.only(top: 1),
                              child: Icon(Icons.check_circle_outline, size: 15, color: Color(0xFF10B981)),
                            ),
                            const SizedBox(width: 9),
                            Expanded(
                              child: Text(
                                title,
                                style: const TextStyle(
                                  fontSize: 12,
                                  color: Color(0xFF7E8694),
                                  height: 1.3,
                                ),
                              ),
                            ),
                          ] else if (isRunning) ...[
                            Padding(
                              padding: const EdgeInsets.only(top: 1),
                              child: Text(
                                '->',
                                style: TextStyle(
                                  fontSize: 13,
                                  fontWeight: FontWeight.bold,
                                  color: DesktopTheme.textPrimary,
                                  fontFamily: 'Consolas',
                                ),
                              ),
                            ),
                            const SizedBox(width: 9),
                            Expanded(
                              child: Text(
                                title,
                                style: TextStyle(
                                  fontSize: 12,
                                  fontWeight: FontWeight.w600,
                                  color: DesktopTheme.textPrimary,
                                  height: 1.3,
                                ),
                              ),
                            ),
                          ] else ...[
                            const Padding(
                              padding: EdgeInsets.only(top: 1),
                              child: Icon(Icons.circle_outlined, size: 14, color: Color(0xFF475569)),
                            ),
                            const SizedBox(width: 9),
                            Expanded(
                              child: Text(
                                title,
                                style: const TextStyle(
                                  fontSize: 12,
                                  color: Color(0xFF94A3B8),
                                  height: 1.3,
                                ),
                              ),
                            ),
                          ],
                        ],
                      ),
                    );
                  },
                );
              }),
            ],
          ),
        ),
      ),
    );
  }

  Widget _buildProjectContextBar() {
    return Obx(() {
      final proj = widget.controller.activeProject.value;
      if (proj == null || proj.isEmpty) {
        return const SizedBox.shrink();
      }

      final branch = widget.controller.activeBranch.value ?? 'main';
      final path = widget.controller.activeProjectPath.value;

      return Container(
        height: 34,
        padding: const EdgeInsets.symmetric(horizontal: 14),
        decoration: BoxDecoration(
          color: DesktopTheme.bgSurface,
          border: Border(bottom: BorderSide(color: DesktopTheme.borderSubtle, width: 0.8)),
        ),
        child: Row(
          children: [
            // Dynamic Project Icon and Color
            Icon(
              DesktopProject.resolveIcon(widget.controller.activeProjectIcon.value),
              size: 14,
              color: () {
                try {
                  final clean = widget.controller.activeProjectColor.value.replaceAll('#', '');
                  if (clean.length == 6) return Color(int.parse('0xFF$clean'));
                } catch (_) {}
                return DesktopTheme.accentCyan;
              }(),
            ),
            const SizedBox(width: 6),
            Text(
              proj,
              style: TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.w600,
                color: DesktopTheme.textPrimary,
              ),
            ),
            if (path != null && path.isNotEmpty) ...[
              const SizedBox(width: 6),
              Flexible(
                child: Text(
                  '— $path',
                  style: TextStyle(
                    fontSize: 11,
                    fontFamily: 'Consolas',
                    color: DesktopTheme.textMuted,
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
            ],
            const SizedBox(width: 14),

            // Branch (Clickable to switch or create)
            InkWell(
              onTap: () => _showBranchPicker(context),
              borderRadius: BorderRadius.circular(4),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 2),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    const Icon(FontAwesomeIcons.codeBranch, size: 11, color: DesktopTheme.accentBrand),
                    const SizedBox(width: 4),
                    Text(
                      branch,
                      style: const TextStyle(
                        fontSize: 11,
                        fontFamily: 'Consolas',
                        fontWeight: FontWeight.w600,
                        color: DesktopTheme.accentBrand,
                      ),
                    ),
                    const SizedBox(width: 4),
                    const Icon(Icons.keyboard_arrow_down, size: 12, color: Color(0xFF64748B)),
                  ],
                ),
              ),
            ),

            const SizedBox(width: 14),

            // Triage Router Mode Badge (Interactive switcher & status)
            Obx(() {
              final mode = widget.controller.currentSessionMode.value;
              Color modeColor;
              IconData modeIcon;
              String modeLabel;

              switch (mode.toLowerCase()) {
                case 'task':
                case 'code':
                  modeColor = const Color(0xFF10B981);
                  modeIcon = Icons.terminal_outlined;
                  modeLabel = 'Task / Code';
                  break;
                case 'explore':
                  modeColor = const Color(0xFF8B5CF6);
                  modeIcon = Icons.travel_explore_outlined;
                  modeLabel = 'Explore / Search';
                  break;
                case 'ralph':
                  modeColor = const Color(0xFFF59E0B);
                  modeIcon = Icons.psychology_outlined;
                  modeLabel = 'Ralph Loop';
                  break;
                case 'admin':
                  modeColor = const Color(0xFFEF4444);
                  modeIcon = Icons.admin_panel_settings_outlined;
                  modeLabel = 'Admin / Ops';
                  break;
                case 'chat':
                default:
                  modeColor = const Color(0xFF38BDF8);
                  modeIcon = Icons.chat_bubble_outline;
                  modeLabel = 'Direct Chat';
                  break;
              }

              return PopupMenuButton<String>(
                tooltip: 'Режим маршрутизатора агента (Triage Router Mode)',
                color: DesktopTheme.bgSurfaceElevated,
                shape: RoundedRectangleBorder(
                  borderRadius: BorderRadius.circular(8),
                  side: BorderSide(color: DesktopTheme.borderSubtle),
                ),
                constraints: const BoxConstraints(minWidth: 320, maxWidth: 420),
                offset: const Offset(0, 26),
                onSelected: (newMode) {
                  widget.controller.currentSessionMode.value = newMode;
                  widget.controller.showTodoWidget.value = (newMode == 'task' || newMode == 'ralph');
                },
                itemBuilder: (ctx) => [
                  PopupMenuItem(
                    value: 'chat',
                    height: 36,
                    child: Row(
                      children: const [
                        Icon(Icons.chat_bubble_outline, size: 14, color: Color(0xFF38BDF8)),
                        SizedBox(width: 8),
                        Text('Direct Chat (Прямой диалог без тулзов)', style: TextStyle(fontSize: 12)),
                      ],
                    ),
                  ),
                  PopupMenuItem(
                    value: 'task',
                    height: 36,
                    child: Row(
                      children: const [
                        Icon(Icons.terminal_outlined, size: 14, color: Color(0xFF10B981)),
                        SizedBox(width: 8),
                        Text('Task / Code (Разработка с тулзами и Todo)', style: TextStyle(fontSize: 12)),
                      ],
                    ),
                  ),
                  PopupMenuItem(
                    value: 'explore',
                    height: 36,
                    child: Row(
                      children: const [
                        Icon(Icons.travel_explore_outlined, size: 14, color: Color(0xFF8B5CF6)),
                        SizedBox(width: 8),
                        Text('Explore / Search (Исследование кодовой базы)', style: TextStyle(fontSize: 12)),
                      ],
                    ),
                  ),
                  PopupMenuItem(
                    value: 'ralph',
                    height: 36,
                    child: Row(
                      children: const [
                        Icon(Icons.psychology_outlined, size: 14, color: Color(0xFFF59E0B)),
                        SizedBox(width: 8),
                        Text('Ralph Loop (Автономный цикл валидации)', style: TextStyle(fontSize: 12)),
                      ],
                    ),
                  ),
                  PopupMenuItem(
                    value: 'admin',
                    height: 36,
                    child: Row(
                      children: const [
                        Icon(Icons.admin_panel_settings_outlined, size: 14, color: Color(0xFFEF4444)),
                        SizedBox(width: 8),
                        Text('Admin / Ops (Инфраструктура и сервер)', style: TextStyle(fontSize: 12)),
                      ],
                    ),
                  ),
                ],
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2.5),
                  decoration: BoxDecoration(
                    color: modeColor.withOpacity(0.12),
                    borderRadius: BorderRadius.circular(4),
                    border: Border.all(color: modeColor.withOpacity(0.4), width: 0.8),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(modeIcon, size: 11, color: modeColor),
                      const SizedBox(width: 5),
                      Text(
                        modeLabel,
                        style: TextStyle(
                          fontSize: 10,
                          fontWeight: FontWeight.w600,
                          color: modeColor,
                        ),
                      ),
                      const SizedBox(width: 3),
                      Icon(Icons.keyboard_arrow_down, size: 11, color: modeColor.withOpacity(0.8)),
                    ],
                  ),
                ),
              );
            }),

            const Spacer(),

            // Right side: 1. Git Changes Badge
            if (widget.controller.hasGitRepo.value) ...[
              InkWell(
                onTap: () => setState(() {
                  isGitToolsOpen = !isGitToolsOpen;
                  if (isGitToolsOpen) isTaskBarOpen = false;
                }),
                borderRadius: BorderRadius.circular(6),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
                  decoration: BoxDecoration(
                    color: isGitToolsOpen
                        ? DesktopTheme.accentBrand.withOpacity(0.18)
                        : DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(
                      color: isGitToolsOpen ? DesktopTheme.accentBrand : DesktopTheme.borderSubtle,
                      width: 0.8,
                    ),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(
                        Icons.assignment_outlined,
                        size: 12,
                        color: isGitToolsOpen ? DesktopTheme.accentBrand : DesktopTheme.textMuted,
                      ),
                      const SizedBox(width: 5),
                      Text(
                        '${DesktopI18n.changesLabel} ',
                        style: TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.w600,
                          color: isGitToolsOpen ? DesktopTheme.accentBrand : DesktopTheme.textSecondary,
                        ),
                      ),
                      Text(
                        '+${widget.controller.gitAdditions.value}',
                        style: const TextStyle(
                          fontSize: 11,
                          fontFamily: 'Consolas',
                          fontWeight: FontWeight.bold,
                          color: Color(0xFF10B981),
                        ),
                      ),
                      const SizedBox(width: 4),
                      Text(
                        '-${widget.controller.gitDeletions.value}',
                        style: const TextStyle(
                          fontSize: 11,
                          fontFamily: 'Consolas',
                          fontWeight: FontWeight.bold,
                          color: Color(0xFFEF4444),
                        ),
                      ),
                      if (widget.controller.gitModifiedFiles.isNotEmpty) ...[
                        const SizedBox(width: 5),
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
                          decoration: BoxDecoration(
                            color: DesktopTheme.accentBrand.withOpacity(0.15),
                            borderRadius: BorderRadius.circular(4),
                          ),
                          child: Text(
                            '${widget.controller.gitModifiedFiles.length} файл.',
                            style: const TextStyle(fontSize: 10, fontFamily: 'Consolas', color: DesktopTheme.accentBrand, fontWeight: FontWeight.bold),
                          ),
                        ),
                      ],
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 8),
            ],

            // Right side: 2. TaskBar Info Badge (placed to the right of Changes!)
            InkWell(
              onTap: () => setState(() {
                isTaskBarOpen = !isTaskBarOpen;
                if (isTaskBarOpen) isGitToolsOpen = false;
              }),
              borderRadius: BorderRadius.circular(6),
              child: Container(
                padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
                decoration: BoxDecoration(
                  color: isTaskBarOpen
                      ? DesktopTheme.accentBrand.withOpacity(0.18)
                      : DesktopTheme.bgSurfaceElevated,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(
                    color: isTaskBarOpen ? DesktopTheme.accentBrand : DesktopTheme.borderSubtle,
                    width: 0.8,
                  ),
                ),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    if (widget.controller.isRunning.value) ...[
                      const SizedBox(
                        width: 10,
                        height: 10,
                        child: CircularProgressIndicator(strokeWidth: 1.5, color: DesktopTheme.accentBrand),
                      ),
                      const SizedBox(width: 5),
                    ] else ...[
                      Icon(
                        Icons.playlist_add_check,
                        size: 13,
                        color: isTaskBarOpen ? DesktopTheme.accentBrand : DesktopTheme.textMuted,
                      ),
                      const SizedBox(width: 5),
                    ],
                    Text(
                      'Таск-бар ',
                      style: TextStyle(
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                        color: isTaskBarOpen ? DesktopTheme.accentBrand : DesktopTheme.textSecondary,
                      ),
                    ),
                    Obx(() {
                      final steps = widget.controller.runTimelineSteps;
                      final doneCount = steps.where((s) => s['status'] == 'done').length;
                      final totalCount = steps.isNotEmpty ? steps.length : (widget.controller.isRunning.value ? 4 : 0);
                      final label = totalCount > 0 ? '$doneCount/$totalCount' : '0/0';
                      return Text(
                        label,
                        style: const TextStyle(
                          fontSize: 11,
                          fontFamily: 'Consolas',
                          fontWeight: FontWeight.bold,
                          color: DesktopTheme.accentBrand,
                        ),
                      );
                    }),
                    const SizedBox(width: 3),
                    Icon(
                      isTaskBarOpen ? Icons.keyboard_arrow_up : Icons.keyboard_arrow_down,
                      size: 12,
                      color: DesktopTheme.textMuted,
                    ),
                  ],
                ),
              ),
            ),
            const SizedBox(width: 8),

            // Right side: 3. Trajectory Badge / Button (opens inspector trajectory tab in side window)
            Tooltip(
              message: DesktopI18n.tr('Открыть траекторию выполнения в боковом окне', 'Open execution trajectory in side panel'),
              child: InkWell(
                onTap: widget.onOpenTrajectory,
                borderRadius: BorderRadius.circular(6),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(
                      color: DesktopTheme.borderSubtle,
                      width: 0.8,
                    ),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(
                        Icons.hub_outlined,
                        size: 13,
                        color: DesktopTheme.accentBrand,
                      ),
                      const SizedBox(width: 5),
                      Text(
                        DesktopI18n.tr('Траектория', 'Trajectory'),
                        style: TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.w600,
                          color: DesktopTheme.textSecondary,
                        ),
                      ),
                      Obx(() {
                        final count = widget.controller.trajectorySteps.length;
                        if (count == 0) return const SizedBox.shrink();
                        return Padding(
                          padding: const EdgeInsets.only(left: 5),
                          child: Container(
                            padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                            decoration: BoxDecoration(
                              color: DesktopTheme.accentBrand.withOpacity(0.15),
                              borderRadius: BorderRadius.circular(4),
                            ),
                            child: Text(
                              '$count',
                              style: const TextStyle(
                                fontSize: 10,
                                fontFamily: 'Consolas',
                                fontWeight: FontWeight.bold,
                                color: DesktopTheme.accentBrand,
                              ),
                            ),
                          ),
                        );
                      }),
                    ],
                  ),
                ),
              ),
            ),
          ],
        ),
      );
    });
  }

  // ==========================================
  // GATEWAY STATUS & CONNECTION LOADER
  // ==========================================
  Widget _buildGatewayStatusBar() {
    return Obx(() {
      final status = widget.controller.wsStatus.value;
      if (status == 'connecting') {
        return Container(
          height: 30,
          width: double.infinity,
          padding: const EdgeInsets.symmetric(horizontal: 16),
          decoration: BoxDecoration(
            color: DesktopTheme.accentBrand.withOpacity(0.08),
            border: Border(bottom: BorderSide(color: DesktopTheme.accentBrand.withOpacity(0.2), width: 0.8)),
          ),
          child: Row(
            children: [
              const SizedBox(
                width: 12,
                height: 12,
                child: CircularProgressIndicator(strokeWidth: 1.5, color: DesktopTheme.accentBrand),
              ),
              const SizedBox(width: 10),
              Builder(
                builder: (context) {
                  final gwAddress = GatewayConfig.getBaseUrl().replaceAll('http://', '');
                  return Text(
                    DesktopI18n.tr(
                      'Подключение к шлюзу OmnesAgent ($gwAddress)...',
                      'Connecting to OmnesAgent Gateway ($gwAddress)...',
                    ),
                    style: const TextStyle(
                      fontSize: 11.5,
                      color: DesktopTheme.accentBrand,
                      fontFamily: 'Consolas',
                      fontWeight: FontWeight.w500,
                    ),
                  );
                },
              ),
            ],
          ),
        );
      } else if (status == 'error' && !isBannerDismissed) {
        return Container(
          height: 32,
          width: double.infinity,
          padding: const EdgeInsets.symmetric(horizontal: 16),
          decoration: BoxDecoration(
            color: const Color(0xFFEF4444).withOpacity(0.12),
            border: Border(bottom: BorderSide(color: const Color(0xFFEF4444).withOpacity(0.3), width: 0.8)),
          ),
          child: Row(
            children: [
              const Icon(Icons.cloud_off_rounded, size: 14, color: Color(0xFFF87171)),
              const SizedBox(width: 8),
              Expanded(
                child: Builder(
                  builder: (context) {
                    final gwAddress = GatewayConfig.getBaseUrl().replaceAll('http://', '');
                    return Text(
                      DesktopI18n.tr(
                        'Шлюз OmnesAgent ($gwAddress) недоступен. Ожидание запуска демона...',
                        'OmnesAgent Gateway ($gwAddress) is offline. Waiting for daemon...',
                      ),
                      style: const TextStyle(fontSize: 11.5, color: Color(0xFFFCA5A5)),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    );
                  },
                ),
              ),
              InkWell(
                onTap: () async {
                  setState(() => isBannerDismissed = false);
                  await DesktopBackendManager.startBackendIfNeeded();
                  await widget.controller.initGatewayConnection();
                },
                borderRadius: BorderRadius.circular(4),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
                  decoration: BoxDecoration(
                    color: const Color(0xFFEF4444).withOpacity(0.2),
                    border: Border.all(color: const Color(0xFFEF4444).withOpacity(0.4), width: 0.8),
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: Text(
                    DesktopI18n.tr('Повторить', 'Retry'),
                    style: const TextStyle(fontSize: 10, fontWeight: FontWeight.bold, color: Colors.white),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              InkWell(
                onTap: () => setState(() => isBannerDismissed = true),
                child: const Icon(Icons.close, size: 13, color: Color(0xFF94A3B8)),
              ),
            ],
          ),
        );
      }
      return const SizedBox.shrink();
    });
  }

  // ==========================================
  // TOP NAV BAR MATCHING AUTHENTIC WINDOWS ADE
  // ==========================================
  Widget _buildTopNavBar(bool hasMessages) {
    final isNewTask = widget.controller.isNewTask.value;

    return Container(
      height: 44,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurface,
        border: Border(bottom: BorderSide(color: DesktopTheme.borderSubtle, width: 0.8)),
      ),
      child: Row(
        children: [
          // If sidebar is collapsed, show expand button
          if (!widget.isSidebarVisible && widget.onToggleSidebar != null) ...[
            Tooltip(
              message: DesktopI18n.tr('Показать боковую панель', 'Show sidebar'),
              child: InkWell(
                onTap: widget.onToggleSidebar,
                borderRadius: BorderRadius.circular(4),
                child: Container(
                  padding: const EdgeInsets.all(5),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(5),
                    border: Border.all(color: DesktopTheme.borderSubtle, width: 0.8),
                  ),
                  child: Transform.flip(
                    flipX: true,
                    child: Icon(
                      Icons.view_sidebar_outlined,
                      size: 14,
                      color: DesktopTheme.textMuted,
                    ),
                  ),
                ),
              ),
            ),
            const SizedBox(width: 8),
          ],

          // Session Tabs / Title
          Expanded(
            child: Obx(() {
              final tabs = widget.controller.openSessionTabs;
              if (tabs.isEmpty || (isNewTask && !hasMessages)) {
                return Row(
                  children: [
                    Text(
                      DesktopI18n.newTask,
                      style: TextStyle(
                        fontSize: 13,
                        fontWeight: FontWeight.w600,
                        color: DesktopTheme.textMuted,
                      ),
                    ),
                  ],
                );
              }

              return SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    for (final tabId in tabs) ...[
                      _buildSessionTab(tabId),
                      const SizedBox(width: 4),
                    ],
                    // Quick add new task tab button
                    InkWell(
                      onTap: () => widget.controller.createNewTask(),
                      borderRadius: BorderRadius.circular(4),
                      child: Container(
                        padding: const EdgeInsets.all(5),
                        child: Icon(Icons.add, size: 14, color: DesktopTheme.textMuted),
                      ),
                    ),
                  ],
                ),
              );
            }),
          ),

          const SizedBox(width: 8),

          // Terminal quick toggle (>_)
          Tooltip(
            message: DesktopI18n.terminalTooltip,
            child: InkWell(
              onTap: widget.controller.toggleTerminal,
              borderRadius: BorderRadius.circular(4),
              child: Container(
                padding: const EdgeInsets.all(5),
                decoration: BoxDecoration(
                  color: widget.controller.isTerminalOpen.value
                      ? DesktopTheme.accentBrand.withOpacity(0.18)
                      : DesktopTheme.bgSurfaceElevated,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(
                    color: widget.controller.isTerminalOpen.value ? DesktopTheme.accentBrand : Colors.transparent,
                    width: 0.8,
                  ),
                ),
                child: Icon(
                  FontAwesomeIcons.terminal,
                  size: 12,
                  color: widget.controller.isTerminalOpen.value ? DesktopTheme.accentBrand : DesktopTheme.textMuted,
                ),
              ),
            ),
          ),
          const SizedBox(width: 8),

          // Side Pane / Inspector toggle ([|])
          Tooltip(
            message: DesktopI18n.toolsTooltip,
            child: InkWell(
              onTap: widget.onToggleTools,
              borderRadius: BorderRadius.circular(4),
              child: Container(
                padding: const EdgeInsets.all(5),
                decoration: BoxDecoration(
                  color: widget.isToolsOpen ? DesktopTheme.accentBrand.withOpacity(0.18) : DesktopTheme.bgSurfaceElevated,
                  borderRadius: BorderRadius.circular(5),
                  border: Border.all(
                    color: widget.isToolsOpen ? DesktopTheme.accentBrand : Colors.transparent,
                    width: 0.8,
                  ),
                ),
                child: Icon(
                  Icons.view_sidebar_outlined,
                  size: 14,
                  color: widget.isToolsOpen ? DesktopTheme.accentBrand : DesktopTheme.textMuted,
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }

  // Helper to build open session tab
  Widget _buildSessionTab(String tabId) {
    final session = widget.controller.sessions[tabId];
    final isActive = widget.controller.activeSessionId.value == tabId;
    final title = session?.title ?? tabId;

    return InkWell(
      onTap: () {
        widget.controller.switchToSession(tabId);
      },
      borderRadius: BorderRadius.circular(6),
      child: Container(
        height: 28,
        constraints: const BoxConstraints(maxWidth: 190),
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(
          color: isActive ? DesktopTheme.bgSurfaceElevated : Colors.transparent,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(
            color: isActive ? DesktopTheme.borderSubtle : Colors.transparent,
            width: 0.8,
          ),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(
              isActive ? Icons.chat_bubble : Icons.chat_bubble_outline,
              size: 11,
              color: isActive ? DesktopTheme.accentSky : DesktopTheme.textMuted,
            ),
            const SizedBox(width: 6),
            Flexible(
              child: Text(
                title,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11,
                  fontWeight: isActive ? FontWeight.w600 : FontWeight.normal,
                  color: isActive ? DesktopTheme.textPrimary : DesktopTheme.textMuted,
                ),
              ),
            ),
            const SizedBox(width: 6),
            InkWell(
              onTap: () => widget.controller.closeSessionTab(tabId),
              borderRadius: BorderRadius.circular(3),
              child: Padding(
                padding: const EdgeInsets.all(2),
                child: Icon(
                  Icons.close,
                  size: 11,
                  color: isActive ? DesktopTheme.textSecondary : DesktopTheme.textMuted,
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }

  // ==========================================
  // GIT TOOLS POPOVER CARD (Screenshot 2 Match)
  // ==========================================
  Widget _buildGitToolsCard() {
    return Container(
      width: 360,
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurface,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: DesktopTheme.borderSubtle, width: 1.0),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withOpacity(DesktopTheme.isDark ? 0.45 : 0.15),
            blurRadius: 16,
            offset: const Offset(0, 6),
          ),
        ],
      ),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Header without three dots icon
          Row(
            children: [
              Text(
                DesktopI18n.gitTools,
                style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
              ),
              const Spacer(),
              InkWell(
                onTap: () => setState(() => isGitToolsOpen = false),
                child: Icon(Icons.close, size: 14, color: DesktopTheme.textMuted),
              ),
            ],
          ),
          const SizedBox(height: 12),

          // Active Group / Project Info Bar
          Obx(() {
            final proj = widget.controller.activeProject.value;
            final grp = widget.controller.activeGroup.value;
            final hasProj = proj != null && proj.isNotEmpty;
            final label = (hasProj ? proj : grp) ?? 'Разное';

            return Container(
              margin: const EdgeInsets.only(bottom: 12),
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: DesktopTheme.borderSubtle, width: 0.8),
              ),
              child: Row(
                children: [
                  Icon(
                    hasProj ? Icons.folder : Icons.grid_view,
                    size: 13,
                    color: DesktopTheme.accentBrand,
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      label,
                      style: TextStyle(
                        fontSize: 11,
                        fontWeight: FontWeight.w600,
                        color: DesktopTheme.textPrimary,
                      ),
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  if (hasProj) ...[
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                      decoration: BoxDecoration(
                        color: DesktopTheme.bgSurface,
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        grp ?? '',
                        style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted),
                      ),
                    ),
                  ],
                ],
              ),
            );
          }),

          // Changes
          Row(
            children: [
              Icon(Icons.assignment_outlined, size: 14, color: DesktopTheme.textMuted),
              const SizedBox(width: 8),
              Text(DesktopI18n.tr('Изменения', 'Changes'), style: TextStyle(fontSize: 12, color: DesktopTheme.textSecondary)),
              const Spacer(),
              Obx(() => Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Text(
                    '+${widget.controller.gitAdditions.value}',
                    style: const TextStyle(fontSize: 12, fontFamily: 'Consolas', fontWeight: FontWeight.bold, color: Color(0xFF10B981)),
                  ),
                  const SizedBox(width: 6),
                  Text(
                    '-${widget.controller.gitDeletions.value}',
                    style: const TextStyle(fontSize: 12, fontFamily: 'Consolas', fontWeight: FontWeight.bold, color: Color(0xFFEF4444)),
                  ),
                ],
              )),
            ],
          ),
          const SizedBox(height: 10),

          // Branch (Clickable to switch or create)
          InkWell(
            onTap: () => _showBranchPicker(context),
            borderRadius: BorderRadius.circular(6),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 3),
              child: Row(
                children: [
                  Icon(FontAwesomeIcons.codeBranch, size: 12, color: DesktopTheme.textMuted),
                  const SizedBox(width: 8),
                  Obx(() => Text(
                    widget.controller.activeBranch.value ?? 'main',
                    style: const TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.accentBrand),
                  )),
                  const SizedBox(width: 4),
                  Icon(Icons.keyboard_arrow_down, size: 14, color: DesktopTheme.textMuted),
                ],
              ),
            ),
          ),
          const SizedBox(height: 10),

          // Commit or push
          Row(
            children: [
              Icon(Icons.commit, size: 14, color: DesktopTheme.textMuted),
              const SizedBox(width: 8),
              Text(DesktopI18n.tr('Коммит или пуш', 'Commit or push'), style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)),
            ],
          ),

          // Granular File List & Accept/Reject actions (Point 2)
          Obx(() {
            final files = widget.controller.gitModifiedFiles;
            if (files.isEmpty) {
              return const SizedBox.shrink();
            }
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const SizedBox(height: 10),
                Divider(height: 1, color: DesktopTheme.borderSubtle),
                const SizedBox(height: 8),
                Row(
                  children: [
                    Text(
                      'Файлы (${files.length})',
                      style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                    ),
                    const Spacer(),
                    InkWell(
                      onTap: () => widget.controller.acceptAllFiles(),
                      child: const Text('Принять все', style: TextStyle(fontSize: 10, color: Color(0xFF10B981), fontWeight: FontWeight.w600)),
                    ),
                    const SizedBox(width: 8),
                    InkWell(
                      onTap: () => widget.controller.rejectAllFiles(),
                      child: const Text('Отклонить все', style: TextStyle(fontSize: 10, color: Color(0xFFEF4444), fontWeight: FontWeight.w600)),
                    ),
                  ],
                ),
                const SizedBox(height: 6),
                ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 140),
                  child: ListView.builder(
                    shrinkWrap: true,
                    itemCount: files.length,
                    itemBuilder: (context, idx) {
                      final file = files[idx];
                      final shortName = file.contains('/') ? file.split('/').last : (file.contains(r'\') ? file.split(r'\').last : file);
                      final isStaged = widget.controller.gitStagedFiles.contains(file);
                      return Padding(
                        padding: const EdgeInsets.symmetric(vertical: 2),
                        child: Row(
                          children: [
                            Icon(Icons.insert_drive_file_outlined, size: 12, color: DesktopTheme.textMuted),
                            const SizedBox(width: 6),
                            Expanded(
                              child: Row(
                                children: [
                                  Flexible(
                                    child: Text(
                                      shortName,
                                      style: TextStyle(fontSize: 11, fontFamily: 'Consolas', color: DesktopTheme.textSecondary),
                                      overflow: TextOverflow.ellipsis,
                                    ),
                                  ),
                                  if (isStaged) ...[
                                    const SizedBox(width: 4),
                                    Container(
                                      padding: const EdgeInsets.symmetric(horizontal: 4, vertical: 1),
                                      decoration: BoxDecoration(
                                        color: const Color(0xFF10B981).withOpacity(0.15),
                                        borderRadius: BorderRadius.circular(2),
                                      ),
                                      child: const Text('staged', style: TextStyle(fontSize: 9, color: Color(0xFF10B981), fontWeight: FontWeight.bold)),
                                    ),
                                  ],
                                ],
                              ),
                            ),
                            Tooltip(
                              message: isStaged ? 'Файл уже принят в индекс Git' : 'Принять файл (git add)',
                              child: InkWell(
                                onTap: () => widget.controller.acceptFile(file),
                                borderRadius: BorderRadius.circular(3),
                                child: Padding(
                                  padding: const EdgeInsets.all(2),
                                  child: Icon(
                                    isStaged ? Icons.check_circle : Icons.check,
                                    size: 14,
                                    color: const Color(0xFF10B981),
                                  ),
                                ),
                              ),
                            ),
                            const SizedBox(width: 4),
                            Tooltip(
                              message: 'Отклонить изменения (git restore/clean)',
                              child: InkWell(
                                onTap: () => widget.controller.rejectFile(file),
                                borderRadius: BorderRadius.circular(3),
                                child: const Padding(
                                  padding: EdgeInsets.all(2),
                                  child: Icon(Icons.close, size: 14, color: Color(0xFFEF4444)),
                                ),
                              ),
                            ),
                          ],
                        ),
                      );
                    },
                  ),
                ),
              ],
            );
          }),
        ],
      ),
    );
  }



  // ==========================================
  // BOTTOM INLINE TERMINAL
  // ==========================================
  Widget _buildBottomTerminal() {
    return Container(
      height: 220,
      margin: const EdgeInsets.fromLTRB(24, 0, 24, 10),
      decoration: BoxDecoration(
        color: DesktopTheme.isDark ? const Color(0xFF090D14) : const Color(0xFFF8FAFC),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: DesktopTheme.borderSubtle, width: 1),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withOpacity(0.3),
            blurRadius: 10,
            offset: const Offset(0, 4),
          ),
        ],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Header
          Container(
            height: 32,
            padding: const EdgeInsets.symmetric(horizontal: 12),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              borderRadius: const BorderRadius.vertical(top: Radius.circular(9)),
              border: Border(bottom: BorderSide(color: DesktopTheme.borderSubtle)),
            ),
            child: Row(
              children: [
                const Icon(FontAwesomeIcons.terminal, size: 11, color: DesktopTheme.accentBrand),
                const SizedBox(width: 8),
                Text(
                  DesktopI18n.terminalConsole,
                  style: TextStyle(fontSize: 11, fontFamily: 'Consolas', fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                ),
                const SizedBox(width: 10),
                Obx(() {
                  final cur = widget.controller.sessions[widget.controller.activeSessionId.value];
                  final path = cur?.projectPath ?? '';
                  if (path.isEmpty) return const SizedBox.shrink();
                  return ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 260),
                    child: Text(
                      path,
                      style: TextStyle(fontSize: 10, fontFamily: 'Consolas', color: DesktopTheme.textMuted),
                      overflow: TextOverflow.ellipsis,
                    ),
                  );
                }),
                const Spacer(),
                // Quick chips
                _buildTerminalChip('cargo check', () => _runBottomCmd('cargo check')),
                const SizedBox(width: 6),
                _buildTerminalChip('git status', () => _runBottomCmd('git status')),
                const SizedBox(width: 6),
                _buildTerminalChip('dir', () => _runBottomCmd('dir')),
                const SizedBox(width: 10),
                InkWell(
                  onTap: widget.controller.clearTerminal,
                  borderRadius: BorderRadius.circular(4),
                  child: Padding(
                    padding: const EdgeInsets.all(4),
                    child: Icon(FontAwesomeIcons.trashCan, size: 11, color: DesktopTheme.textMuted),
                  ),
                ),
                const SizedBox(width: 6),
                InkWell(
                  onTap: () => widget.controller.isTerminalOpen.value = false,
                  borderRadius: BorderRadius.circular(4),
                  child: Padding(
                    padding: const EdgeInsets.all(4),
                    child: Icon(Icons.close, size: 13, color: DesktopTheme.textMuted),
                  ),
                ),
              ],
            ),
          ),

          // Output Lines
          Expanded(
            child: Obx(() {
              final lines = widget.controller.terminalLines;
              return ListView.builder(
                controller: _bottomTerminalScroll,
                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                itemCount: lines.length,
                itemBuilder: (context, idx) {
                  final line = lines[idx];
                  Color col = const Color(0xFFE2E8F0);
                  FontWeight fw = FontWeight.normal;
                  if (line.startsWith('>')) {
                    col = DesktopTheme.accentBrand;
                    fw = FontWeight.bold;
                  } else if (line.contains('[STDERR]') || line.contains('[ОШИБКА]') || line.contains('error')) {
                    col = const Color(0xFFF87171);
                  } else if (line.contains('Finished') || line.contains('passed') || line.contains('код 0')) {
                    col = const Color(0xFF34D399);
                  } else if (line.contains('Compiling') || line.contains('Analyzing')) {
                    col = const Color(0xFFFBBF24);
                  }
                  return Padding(
                    padding: const EdgeInsets.symmetric(vertical: 1),
                    child: SelectableText(
                      line,
                      style: TextStyle(fontSize: 11, fontFamily: 'Consolas', color: col, fontWeight: fw, height: 1.35),
                    ),
                  );
                },
              );
            }),
          ),

          // Quick stdin responses bar (Point 5)
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              border: Border(top: BorderSide(color: DesktopTheme.borderSubtle)),
            ),
            child: Row(
              children: [
                Text(
                  'Быстрый ввод (stdin):',
                  style: TextStyle(fontSize: 10, fontFamily: 'Consolas', color: DesktopTheme.textMuted),
                ),
                const SizedBox(width: 8),
                _buildTerminalQuickStdinChip('y', () => widget.controller.sendTerminalStdin('y')),
                const SizedBox(width: 6),
                _buildTerminalQuickStdinChip('n', () => widget.controller.sendTerminalStdin('n')),
                const SizedBox(width: 6),
                _buildTerminalQuickStdinChip('Enter', () => widget.controller.sendTerminalStdin('')),
                const SizedBox(width: 6),
                _buildTerminalQuickStdinChip('Ctrl+C', () => widget.controller.sendTerminalStdin('^C'), isDanger: true),
              ],
            ),
          ),

          // Input prompt
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: const Color(0xFF05070B),
              border: Border(top: BorderSide(color: DesktopTheme.borderSubtle)),
              borderRadius: const BorderRadius.vertical(bottom: Radius.circular(9)),
            ),
            child: Row(
              children: [
                const Text(
                  '> ',
                  style: TextStyle(fontSize: 13, fontFamily: 'Consolas', fontWeight: FontWeight.bold, color: DesktopTheme.accentBrand),
                ),
                Expanded(
                  child: TextField(
                    controller: _bottomTerminalInput,
                    style: const TextStyle(fontSize: 11, fontFamily: 'Consolas', color: Colors.white),
                    decoration: const InputDecoration(
                      hintText: 'Введите команду (например: cargo check, git status, dir)...',
                      hintStyle: TextStyle(fontSize: 11, fontFamily: 'Consolas', color: Color(0xFF64748B)),
                      isDense: true,
                      border: InputBorder.none,
                      contentPadding: EdgeInsets.symmetric(vertical: 4),
                    ),
                    onSubmitted: (val) => _runBottomCmd(val),
                  ),
                ),
                Obx(() {
                  if (widget.controller.isTerminalRunning.value) {
                    return const SizedBox(
                      width: 14,
                      height: 14,
                      child: CircularProgressIndicator(strokeWidth: 2, color: DesktopTheme.accentBrand),
                    );
                  }
                  return InkWell(
                    onTap: () => _runBottomCmd(_bottomTerminalInput.text),
                    borderRadius: BorderRadius.circular(4),
                    child: const Padding(
                      padding: EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                      child: Icon(Icons.arrow_forward, size: 14, color: DesktopTheme.accentBrand),
                    ),
                  );
                }),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildTerminalChip(String label, VoidCallback onTap) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(4),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
        decoration: BoxDecoration(
          color: DesktopTheme.bgCanvas,
          borderRadius: BorderRadius.circular(4),
          border: Border.all(color: DesktopTheme.borderSubtle),
        ),
        child: Text(
          label,
          style: const TextStyle(fontSize: 10, fontFamily: 'Consolas', color: Color(0xFF94A3B8)),
        ),
      ),
    );
  }

  void _runBottomCmd(String raw) {
    final cmd = raw.trim();
    if (cmd.isEmpty) return;
    _bottomTerminalInput.clear();
    widget.controller.executeTerminalCommand(cmd).then((_) {
      if (_bottomTerminalScroll.hasClients) {
        _bottomTerminalScroll.animateTo(
          _bottomTerminalScroll.position.maxScrollExtent + 60,
          duration: const Duration(milliseconds: 200),
          curve: Curves.easeOut,
        );
      }
    });
  }

  // ==========================================
  // NEW TASK / WELCOME SCREEN
  // ==========================================
  Widget _buildNewTaskWelcomeScreen() {
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.symmetric(horizontal: 24, vertical: 20),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 780),
          child: Column(
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              const SizedBox(height: 10),
              Text(
                DesktopI18n.startNewTaskTitle,
                style: TextStyle(
                  fontSize: 28,
                  fontWeight: FontWeight.w400,
                  fontFamily: 'Georgia',
                  letterSpacing: 0.4,
                  color: DesktopTheme.textPrimary,
                ),
                textAlign: TextAlign.center,
              ),
              const SizedBox(height: 32),

              // Central Composer Card
              _buildComposerCard(isHero: true),

              const SizedBox(height: 20),

              // Subscriber announcement banner
              if (!isBannerDismissed)
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: Row(
                    children: [
                      Icon(Icons.campaign_outlined, size: 16, color: DesktopTheme.textMuted),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Text(
                          DesktopI18n.bannerText,
                          style: const TextStyle(
                            fontSize: 12,
                            color: Color(0xFF94A3B8),
                            height: 1.3,
                          ),
                        ),
                      ),
                      InkWell(
                        onTap: () => setState(() => isBannerDismissed = true),
                        child: const Icon(Icons.close, size: 15, color: Color(0xFF64748B)),
                      ),
                    ],
                  ),
                ),

              const SizedBox(height: 20),

              // Stack-adaptive dynamic template cards via ProjectAnalyzer
              Row(
                children: _getDynamicTemplateCards(),
              ),
            ],
          ),
        ),
      ),
    );
  }

  List<Widget> _getDynamicTemplateCards() {
    final projPath = widget.controller.activeProjectPath.value ?? '';
    final analysis = ProjectAnalyzer.analyze(projPath);
    final stack = analysis.detectedStack.toLowerCase();

    String title1 = DesktopI18n.standupGitTitle;
    String desc1 = DesktopI18n.standupGitDesc;
    String prompt1 = DesktopI18n.standupPrompt;
    IconData icon1 = Icons.commit_outlined;

    String title2 = DesktopI18n.ciFailuresTitle;
    String desc2 = DesktopI18n.ciFailuresDesc;
    String prompt2 = DesktopI18n.ciFailuresPrompt;
    IconData icon2 = Icons.bug_report_outlined;

    String title3 = DesktopI18n.customizeTitle;
    String desc3 = DesktopI18n.customizeDesc;
    String prompt3 = DesktopI18n.tr(
      'Помоги настроить и кастомизировать конфигурацию текущего рабочего пространства под мой стек технологий.',
      'Help configure and customize the current workspace settings for my tech stack.',
    );
    IconData icon3 = Icons.tune_outlined;

    if (stack.contains('rust')) {
      title1 = 'Cargo Test & Clippy';
      desc1 = 'Запуск тестов и проверка линтером clippy в воркспейсе';
      prompt1 = 'Выполни `cargo test --workspace` и `cargo clippy --all-targets`, выяви предупреждения и устрани найденные ошибки.';
      icon1 = FontAwesomeIcons.rust;

      title2 = 'Архитектура крейтов';
      desc2 = 'Анализ зависимостей и изоляции модулей в backend/';
      prompt2 = 'Проанализируй архитектуру крейтов Cargo.toml, зависимости и публичные API. Сформируй рекомендации по модульности.';
      icon2 = Icons.account_tree_outlined;

      title3 = 'Git Standup';
      desc3 = DesktopI18n.standupGitDesc;
      prompt3 = DesktopI18n.standupPrompt;
      icon3 = Icons.history_edu_outlined;
    } else if (stack.contains('flutter') || stack.contains('dart')) {
      title1 = 'Flutter Test & Analyze';
      desc1 = 'Проверка линтера Dart и запуск тестов виджетов';
      prompt1 = 'Выполни `flutter analyze` и `flutter test`, проверь линтер и синтаксис Dart файлов.';
      icon1 = Icons.flutter_dash;

      title2 = 'UI & Дизайн-система';
      desc2 = 'Аудит компонентов Cyber UI и адаптивности';
      prompt2 = 'Проведи инспекцию виджетов UI, соответствия правилам темной/светлой темы и отсутствия переполнений (overflow).';
      icon2 = Icons.palette_outlined;

      title3 = 'Git Standup';
      desc3 = DesktopI18n.standupGitDesc;
      prompt3 = DesktopI18n.standupPrompt;
      icon3 = Icons.history_edu_outlined;
    } else if (stack.contains('python')) {
      title1 = 'Pytest & Ruff';
      desc1 = 'Запуск модульных тестов и быстрая проверка линтером';
      prompt1 = 'Запусти `pytest` и проверку линтером `ruff check .`, исправь ошибки форматирования и типизации.';
      icon1 = FontAwesomeIcons.python;

      title2 = 'Рефакторинг кода';
      desc2 = 'Добавление type hints и документации к модулям';
      prompt2 = 'Проверь Python-код на соответствие PEP 8, добавь строгие type hints и docstring комментарии.';
      icon2 = Icons.auto_fix_high_outlined;

      title3 = 'Git Standup';
      desc3 = DesktopI18n.standupGitDesc;
      prompt3 = DesktopI18n.standupPrompt;
      icon3 = Icons.history_edu_outlined;
    } else if (stack.contains('web') || stack.contains('node')) {
      title1 = 'NPM Test & Lint';
      desc1 = 'Запуск тестов и валидация TypeScript / ESLint';
      prompt1 = 'Выполни `npm test` и `npm run lint`, исправь ошибки компиляции и проверки стилей.';
      icon1 = FontAwesomeIcons.nodeJs;

      title2 = 'Веб-компоненты';
      desc2 = 'Оптимизация рендеринга и доступности компонентов';
      prompt2 = 'Проанализируй структуру веб-компонентов и работу со стейтом.';
      icon2 = Icons.web_asset_outlined;

      title3 = 'Git Standup';
      desc3 = DesktopI18n.standupGitDesc;
      prompt3 = DesktopI18n.standupPrompt;
      icon3 = Icons.history_edu_outlined;
    }

    return [
      Expanded(
        child: _buildTemplateCard(
          title: title1,
          desc: desc1,
          icon: icon1,
          onTap: () {
            widget.controller.inputController.text = prompt1;
          },
        ),
      ),
      const SizedBox(width: 12),
      Expanded(
        child: _buildTemplateCard(
          title: title2,
          desc: desc2,
          icon: icon2,
          onTap: () {
            widget.controller.inputController.text = prompt2;
          },
        ),
      ),
      const SizedBox(width: 12),
      Expanded(
        child: _buildTemplateCard(
          title: title3,
          desc: desc3,
          icon: icon3,
          onTap: () {
            widget.controller.inputController.text = prompt3;
          },
        ),
      ),
    ];
  }

  Widget _buildTemplateCard({
    required String title,
    required String desc,
    IconData icon = Icons.nightlight_round,
    required VoidCallback onTap,
  }) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(12),
      child: Container(
        height: 110,
        padding: const EdgeInsets.all(14),
        decoration: BoxDecoration(
          color: DesktopTheme.bgSurfaceElevated,
          borderRadius: BorderRadius.circular(12),
          border: Border.all(color: DesktopTheme.borderSubtle),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Icon(icon, size: 14, color: DesktopTheme.accentBrand),
                const SizedBox(width: 8),
                Expanded(
                  child: Text(
                    title,
                    style: TextStyle(
                      fontSize: 13,
                      fontWeight: FontWeight.bold,
                      color: DesktopTheme.textPrimary,
                    ),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ],
            ),
            const SizedBox(height: 8),
            Text(
              desc,
              style: TextStyle(
                fontSize: 11,
                color: DesktopTheme.textMuted,
                height: 1.35,
              ),
              maxLines: 3,
              overflow: TextOverflow.ellipsis,
            ),
          ],
        ),
      ),
    );
  }

  // ==========================================
  // COMPOSER CARD (Hero & Floating)
  // ==========================================
  Widget _buildComposerCard({bool isHero = false}) {
    final cardWidget = AnimatedContainer(
      duration: const Duration(milliseconds: 200),
      curve: Curves.easeOut,
      decoration: BoxDecoration(
        color: isDropHovering
            ? DesktopTheme.bgSurfaceElevated
            : DesktopTheme.bgSurface,
        borderRadius: BorderRadius.circular(16),
        border: Border.all(
          color: isDropHovering
              ? DesktopTheme.accentBrand
              : DesktopTheme.borderSubtle,
          width: isDropHovering ? 2.0 : 1.2,
        ),
        boxShadow: [
          BoxShadow(
            color: isDropHovering
                ? DesktopTheme.accentBrand.withOpacity(0.35)
                : (DesktopTheme.isDark ? Colors.black.withOpacity(0.35) : Colors.black.withOpacity(0.06)),
            blurRadius: isDropHovering ? 28 : 24,
            offset: const Offset(0, 8),
          ),
        ],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // 1. Top inside row: Project & Branch switchers (Hero mode) on the left, Rules & Context indicators on the top-right
          Padding(
            padding: const EdgeInsets.only(left: 14, top: 10, right: 14),
            child: Row(
              children: [
                if (isHero && widget.controller.activeProject.value != null && widget.controller.activeProject.value!.isNotEmpty) ...[
                  _buildProjectChip(),
                  const SizedBox(width: 8),
                  _buildBranchChip(),
                  const SizedBox(width: 8),
                ],
                // Mode Switcher (Fast, DeepCode, Architect, RalphLoop)
                Obx(() => AgentModeSwitcher(
                  currentMode: widget.controller.currentExecutionMode.value,
                  onModeChanged: widget.controller.setExecutionMode,
                )),
                const Spacer(),
                // Top-right corner: System file icon (AGENTS.md) + Circular progress context indicator
                _buildProjectRulesIconButton(),
                const SizedBox(width: 6),
                _buildCircularContextIndicator(),
              ],
            ),
          ),

          // Context Budget Gauge Bar (tap to open ContextBreakdownPopover)
          Obx(() {
            final budget = widget.controller.currentContextBudget.value;
            if (budget == null) return const SizedBox.shrink();
            return Padding(
              padding: const EdgeInsets.only(left: 14, right: 14, top: 6),
              child: InkWell(
                onTap: () => _showContextBreakdownPopover(context, budget),
                borderRadius: BorderRadius.circular(6),
                child: ContextBudgetBar(budget: budget),
              ),
            );
          }),

          // Drag & Drop hover banner indicator
          if (isDropHovering)
            Container(
              margin: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
              decoration: BoxDecoration(
                color: DesktopTheme.accentBrand.withOpacity(0.12),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.5)),
              ),
              child: Row(
                children: [
                  const Icon(Icons.file_download, size: 16, color: DesktopTheme.accentBrand),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      DesktopI18n.tr(
                        'Отпустите файлы или папки для добавления ссылки (@path)',
                        'Drop files or folders to attach reference (@path)',
                      ),
                      style: const TextStyle(
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                        color: DesktopTheme.accentBrand,
                      ),
                    ),
                  ),
                ],
              ),
            ),

          // 1.9 Image attachment previews (thumbnails before sending)
          _buildImageAttachmentPreviews(),

          // 2. Attachment chips if any
          Obx(() {
            if (widget.controller.attachments.isEmpty) return const SizedBox.shrink();
            return Padding(
              padding: const EdgeInsets.only(left: 14, top: 10, right: 14),
              child: Wrap(
                spacing: 6,
                runSpacing: 6,
                children: List.generate(widget.controller.attachments.length, (idx) {
                  final att = widget.controller.attachments[idx];
                  return Container(
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                    decoration: BoxDecoration(
                      color: DesktopTheme.bgSurfaceElevated,
                      borderRadius: BorderRadius.circular(6),
                      border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.4)),
                    ),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          att.contains('screenshot') || att.contains('.png') || att.contains('.jpg')
                              ? Icons.image
                              : Icons.insert_drive_file,
                          size: 12,
                          color: att.contains('screenshot') || att.contains('.png') || att.contains('.jpg')
                              ? const Color(0xFF10B981)
                              : DesktopTheme.accentBrand,
                        ),
                        const SizedBox(width: 4),
                        Text(
                          att.contains(r'\') ? att.split(r'\').last : (att.contains('/') ? att.split('/').last : att),
                          style: TextStyle(fontSize: 11, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                        ),
                        const SizedBox(width: 4),
                        InkWell(
                          onTap: () => widget.controller.removeAttachment(idx),
                          child: Icon(Icons.close, size: 12, color: DesktopTheme.textMuted),
                        ),
                      ],
                    ),
                  );
                }),
              ),
            );
          }),

          // 2.0 RateLimitWatchdog card on HTTP 429
          _buildRateLimitWatchdogCard(),

          // 2.1 Pending Queued Prompt Bar if any
          _buildQueuedPromptBar(),

          // 2.2 Slash-command suggestion menu
          _buildSlashCommandMenu(),

          // 3. Multi-line Input field
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 10),
            child: Focus(
              onKeyEvent: (node, event) {
                if (event is KeyDownEvent &&
                    (event.logicalKey == LogicalKeyboardKey.enter ||
                     event.logicalKey == LogicalKeyboardKey.numpadEnter) &&
                    !HardwareKeyboard.instance.isShiftPressed) {
                  // While the slash-command menu is open, Enter applies the
                  // top match instead of sending the literal text.
                  final query = slashCommandQuery(widget.controller.inputController.text);
                  final matches = query == null ? const <SlashCommand>[] : matchSlashCommands(query);
                  if (matches.isNotEmpty) {
                    widget.controller.applySlashCommand(matches.first);
                  } else {
                    widget.controller.sendMessage();
                  }
                  return KeyEventResult.handled;
                }
                return KeyEventResult.ignored;
              },
              child: TextField(
                controller: widget.controller.inputController,
                focusNode: widget.controller.inputFocusNode,
                maxLines: isHero ? 4 : 3,
                minLines: isHero ? 2 : 1,
                style: TextStyle(fontSize: 14, color: DesktopTheme.textPrimary, height: 1.4),
                decoration: InputDecoration(
                  hintText: isHero
                      ? DesktopI18n.heroInputHint
                      : DesktopI18n.promptPlaceholder,
                  hintStyle: TextStyle(fontSize: 13, color: DesktopTheme.textMuted),
                  border: InputBorder.none,
                  enabledBorder: InputBorder.none,
                  focusedBorder: InputBorder.none,
                  isDense: true,
                  contentPadding: EdgeInsets.zero,
                ),
                onSubmitted: (_) => widget.controller.sendMessage(),
              ),
            ),
          ),

          // 4. Bottom Controls Row: [+] [Mode] ... [Model] [Max] [Up]
          Padding(
            padding: const EdgeInsets.only(left: 12, right: 12, bottom: 10),
            child: Row(
              children: [
                // [+] Add Context Button & Popup
                _buildAddMenuButton(),
                const SizedBox(width: 8),

                // [Permission Mode]
                _buildPermissionModeMenuButton(),

                const Spacer(),

                // [Provider]
                _buildProviderMenuButton(),
                const SizedBox(width: 8),

                // [Model]
                _buildModelMenuButton(),
                const SizedBox(width: 8),

                // [Thought Level]
                _buildThoughtLevelMenuButton(),
                const SizedBox(width: 8),

                // [Voice Input Button]
                _buildVoiceInputButton(),
                const SizedBox(width: 8),

                // [↑ Send Button]
                _buildSendButton(),
              ],
            ),
          ),
        ],
      ),
    );

    return DropTarget(
      onDragEntered: (details) {
        setState(() => isDropHovering = true);
      },
      onDragExited: (details) {
        setState(() => isDropHovering = false);
      },
      onDragDone: (details) {
        setState(() => isDropHovering = false);
        for (final file in details.files) {
          widget.controller.attachPathToPrompt(file.path);
        }
      },
      child: DragTarget<String>(
        onWillAcceptWithDetails: (details) => true,
        onMove: (details) {
          if (!isDropHovering) setState(() => isDropHovering = true);
        },
        onLeave: (data) {
          setState(() => isDropHovering = false);
        },
        onAcceptWithDetails: (details) {
          setState(() => isDropHovering = false);
          widget.controller.attachPathToPrompt(details.data);
        },
        builder: (context, candidateData, rejectedData) => cardWidget,
      ),
    );
  }

  /// Sleek cyber loading indicator when agent is processing
  Widget _buildAgentGeneratingIndicator() {
    return Padding(
      padding: const EdgeInsets.only(bottom: 20),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Container(
                width: 22,
                height: 22,
                decoration: BoxDecoration(
                  color: DesktopTheme.accentBrand.withOpacity(0.2),
                  borderRadius: BorderRadius.circular(4),
                ),
                child: const Center(
                  child: Icon(Icons.auto_awesome, size: 13, color: DesktopTheme.accentBrand),
                ),
              ),
              const SizedBox(width: 8),
              Text(
                'OmnesAgent',
                style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
              ),
              const SizedBox(width: 8),
              Container(
                padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                decoration: BoxDecoration(
                  color: DesktopTheme.bgSurfaceElevated,
                  borderRadius: BorderRadius.circular(4),
                ),
                child: Obx(() => Text(
                  widget.controller.activeModel.value,
                  style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted, fontFamily: 'Consolas'),
                )),
              ),
            ],
          ),
          const SizedBox(height: 8),
          Container(
            width: double.infinity,
            padding: const EdgeInsets.symmetric(horizontal: 16, vertical: 14),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurface,
              borderRadius: BorderRadius.circular(8),
              border: Border.all(color: DesktopTheme.borderSubtle),
            ),
            child: Row(
              children: [
                Container(
                  width: 20,
                  height: 20,
                  padding: const EdgeInsets.all(3),
                  child: const CircularProgressIndicator(
                    strokeWidth: 2,
                    valueColor: AlwaysStoppedAnimation<Color>(DesktopTheme.accentBrand),
                  ),
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Text(
                        'OmnesAgent формирует ответ...',
                        style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, color: Color(0xFFE2E8F0)),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        'Шлюз выполняет анализ контекста и формирует решение задачи',
                        style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
                      ),
                    ],
                  ),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  Widget _buildBottomFloatingComposer() {
    return Container(
      padding: const EdgeInsets.fromLTRB(24, 0, 24, 16),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 820),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            _buildBudgetWarningBanner(),
            _buildApprovalsBanner(),
            _buildQuestionsBanner(),
            _buildComposerCard(isHero: false),
          ],
        ),
      ),
    );
  }

  /// §8.1.1 (#11692): the gateway latches at most one `budget_warning` per turn
  /// when recorded spend crosses `cost.warn_at_percent`. Shown as a passive
  /// amber banner above the composer (no action required — the turn keeps
  /// running); cleared when a new turn starts.
  Widget _buildBudgetWarningBanner() {
    return Obx(() {
      final warning = widget.controller.budgetWarning.value;
      if (warning == null) return const SizedBox.shrink();

      final isMonthly = warning.period == 'month';
      final periodLabel = isMonthly
          ? DesktopI18n.tr('месячный лимит', 'monthly limit')
          : DesktopI18n.tr('дневной лимит', 'daily limit');
      final percent = warning.limitUsd > 0
          ? (warning.currentUsd / warning.limitUsd * 100).clamp(0, 999).toStringAsFixed(0)
          : '—';

      return Padding(
        padding: const EdgeInsets.only(bottom: 12),
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 12),
          decoration: BoxDecoration(
            color: DesktopTheme.statusWarning.withOpacity(0.10),
            borderRadius: BorderRadius.circular(12),
            border: Border.all(color: DesktopTheme.statusWarning.withOpacity(0.6), width: 1.2),
          ),
          child: Row(
            children: [
              UiIcon('warning', size: 18, color: DesktopTheme.statusWarning),
              const SizedBox(width: 12),
              Expanded(
                child: Text.rich(
                  TextSpan(
                    style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary),
                    children: [
                      TextSpan(
                        text: DesktopI18n.tr('Предупреждение о бюджете: ', 'Budget warning: '),
                        style: const TextStyle(
                          fontWeight: FontWeight.bold,
                          color: DesktopTheme.statusWarning,
                        ),
                      ),
                      TextSpan(
                        text: '\$${warning.currentUsd.toStringAsFixed(2)} / '
                            '\$${warning.limitUsd.toStringAsFixed(2)} '
                            '($percent%) — $periodLabel',
                      ),
                    ],
                  ),
                ),
              ),
            ],
          ),
        ),
      );
    });
  }

  Widget _buildQuestionsBanner() {
    return Obx(() {
      final questions = widget.controller.pendingQuestions;
      if (questions.isEmpty) return const SizedBox.shrink();

      return Padding(
        padding: const EdgeInsets.only(bottom: 12),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: List.generate(questions.length, (idx) {
            final q = questions[idx];
            final prompt = q['prompt']?.toString() ?? '';
            final rawOptions = q['options'];
            final options = rawOptions is List
                ? rawOptions.map((e) => e.toString()).toList()
                : <String>[];
            final timeout = q['timeout_secs'];

            return Container(
              margin: const EdgeInsets.only(bottom: 8),
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                borderRadius: BorderRadius.circular(12),
                border: Border.all(color: DesktopTheme.accentCyan.withOpacity(0.6), width: 1.2),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Row(
                    children: [
                      Text(
                        DesktopI18n.tr('Вопрос от агента:', 'Agent question:'),
                        style: TextStyle(
                          fontSize: 12,
                          fontWeight: FontWeight.bold,
                          color: DesktopTheme.accentCyan,
                        ),
                      ),
                      if (timeout != null) ...[
                        const Spacer(),
                        Text(
                          '${timeout}s',
                          style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
                        ),
                      ],
                    ],
                  ),
                  const SizedBox(height: 6),
                  Text(
                    prompt,
                    style: TextStyle(fontSize: 13, color: DesktopTheme.textPrimary),
                  ),
                  const SizedBox(height: 10),
                  Wrap(
                    spacing: 8,
                    runSpacing: 8,
                    children: [
                      for (final opt in options)
                        ElevatedButton(
                          onPressed: () => widget.controller.answerQuestion(idx, opt),
                          style: ElevatedButton.styleFrom(
                            backgroundColor: DesktopTheme.accentCyan,
                            foregroundColor: Colors.black,
                            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                          ),
                          child: Text(opt, style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600)),
                        ),
                      OutlinedButton(
                        onPressed: () => widget.controller.dismissQuestion(idx),
                        style: OutlinedButton.styleFrom(
                          foregroundColor: DesktopTheme.textSecondary,
                          side: BorderSide(color: DesktopTheme.borderSubtle),
                          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                        ),
                        child: Text(
                          DesktopI18n.tr('Отмена', 'Dismiss'),
                          style: const TextStyle(fontSize: 12),
                        ),
                      ),
                    ],
                  ),
                ],
              ),
            );
          }),
        ),
      );
    });
  }

  Widget _buildApprovalsBanner() {
    return Obx(() {
      final approvals = widget.controller.pendingApprovals;
      if (approvals.isEmpty) return const SizedBox.shrink();

      return Padding(
        padding: const EdgeInsets.only(bottom: 12),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: List.generate(approvals.length, (idx) {
            final app = approvals[idx];
            final tool = app['tool_name'] ?? 'tool';
            final summary = app['arguments_summary'] ?? '';
            final rawArgs = app['arguments'];
            final argsMap = rawArgs is Map ? Map<String, dynamic>.from(rawArgs) : null;
            final timeout = app['timeout_secs'];

            return Container(
              margin: const EdgeInsets.only(bottom: 8),
              padding: const EdgeInsets.all(14),
              decoration: BoxDecoration(
                color: const Color(0xFF1E1B18),
                borderRadius: BorderRadius.circular(12),
                border: Border.all(color: const Color(0xFFF59E0B).withOpacity(0.6), width: 1.2),
                boxShadow: [
                  BoxShadow(
                    color: const Color(0xFFF59E0B).withOpacity(0.12),
                    blurRadius: 12,
                    offset: const Offset(0, 4),
                  ),
                ],
              ),
              child: Row(
                children: [
                  Container(
                    padding: const EdgeInsets.all(8),
                    decoration: BoxDecoration(
                      color: const Color(0xFFF59E0B).withOpacity(0.2),
                      shape: BoxShape.circle,
                    ),
                    child: const Icon(Icons.security, size: 18, color: Color(0xFFF59E0B)),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            Text(
                              DesktopI18n.tr('Требуется согласование действия:', 'Approval required:'),
                              style: const TextStyle(fontSize: 12, fontWeight: FontWeight.bold, color: Color(0xFFF59E0B)),
                            ),
                            const SizedBox(width: 6),
                            Container(
                              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                              decoration: BoxDecoration(
                                color: DesktopTheme.bgSurfaceElevated,
                                borderRadius: BorderRadius.circular(4),
                              ),
                              child: Text(
                                tool.toString(),
                                style: TextStyle(fontSize: 11, fontFamily: 'Consolas', color: DesktopTheme.accentCyan, fontWeight: FontWeight.bold),
                              ),
                            ),
                            if (timeout != null) ...[
                              const Spacer(),
                              Text(
                                '${timeout}s',
                                style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
                              ),
                            ],
                          ],
                        ),
                        if (summary.toString().isNotEmpty) ...[
                          const SizedBox(height: 4),
                          Text(
                            summary.toString(),
                            style: TextStyle(fontSize: 11, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                            maxLines: 2,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ],
                        if (argsMap != null && argsMap.isNotEmpty) ...[
                          const SizedBox(height: 6),
                          Container(
                            width: double.infinity,
                            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 6),
                            decoration: BoxDecoration(
                              color: DesktopTheme.bgSurfaceElevated,
                              borderRadius: BorderRadius.circular(6),
                              border: Border.all(color: DesktopTheme.borderSubtle),
                            ),
                            child: Text(
                              argsMap.entries.map((e) => '${e.key}: ${e.value}').join('\n'),
                              style: TextStyle(
                                fontSize: 11,
                                fontFamily: 'Consolas',
                                color: DesktopTheme.textSecondary,
                              ),
                              maxLines: 4,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ),
                        ],
                      ],
                    ),
                  ),
                  const SizedBox(width: 14),
                  OutlinedButton(
                    onPressed: () => widget.controller.denyAction(idx),
                    style: OutlinedButton.styleFrom(
                      foregroundColor: const Color(0xFFEF4444),
                      side: const BorderSide(color: Color(0xFFEF4444)),
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                    ),
                    child: Text(DesktopI18n.tr('Запретить', 'Deny'), style: const TextStyle(fontSize: 12)),
                  ),
                  const SizedBox(width: 8),
                  ElevatedButton(
                    onPressed: () => widget.controller.approveAction(idx),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: const Color(0xFF10B981),
                      foregroundColor: Colors.white,
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                    ),
                    child: Text(DesktopI18n.tr('Разрешить', 'Approve'), style: const TextStyle(fontSize: 12, fontWeight: FontWeight.bold)),
                  ),
                ],
              ),
            );
          }),
        ),
      );
    });
  }

  // ==========================================
  // CHAT TIMELINE (Active Task Run)
  // ==========================================
  /// Индексы сообщений пользователя (начала ходов диалога).
  List<int> _userTurnIndices() {
    final indices = <int>[];
    for (var i = 0; i < widget.controller.messages.length; i++) {
      if (widget.controller.messages[i].chatMessageType == ChatMessageType.user) {
        indices.add(i);
      }
    }
    _turnKeys.removeWhere((key, _) => !indices.contains(key));
    return indices;
  }

  String _turnPreview(String text) {
    final flat = text.replaceAll(RegExp(r'\s+'), ' ').trim();
    return flat.isEmpty ? '—' : (flat.length > 56 ? '${flat.substring(0, 56)}…' : flat);
  }

  /// Активный ход — последний, чьё начало выше ~35% высоты вьюпорта.
  void _updateActiveTurn(List<int> turns) {
    if (turns.isEmpty) return;
    var best = 0;
    for (var ordinal = 0; ordinal < turns.length; ordinal++) {
      final ctx = _turnKeys[turns[ordinal]]?.currentContext;
      if (ctx == null) continue;
      final box = ctx.findRenderObject();
      if (box is! RenderBox || !box.attached) continue;
      final scrollable = Scrollable.maybeOf(ctx);
      final vpBox = scrollable?.context.findRenderObject();
      if (vpBox is! RenderBox || !vpBox.attached) continue;
      final rel = box.localToGlobal(Offset.zero).dy - vpBox.localToGlobal(Offset.zero).dy;
      if (rel <= vpBox.size.height * 0.35) best = ordinal;
    }
    if (best != _activeTurnOrdinal) {
      setState(() => _activeTurnOrdinal = best);
    }
  }

  void _jumpToTurn(List<int> turns, int ordinal) {
    if (ordinal < 0 || ordinal >= turns.length) return;
    final ctx = _turnKeys[turns[ordinal]]?.currentContext;
    if (ctx == null) return;
    widget.controller.isAutoScrollEnabled.value = false;
    Scrollable.ensureVisible(
      ctx,
      duration: const Duration(milliseconds: 260),
      curve: Curves.easeOutCubic,
      alignment: 0.02,
    );
  }

  Widget _buildChatTimeline() {
    final turns = _userTurnIndices();
    return Stack(
      children: [
        // Turn rail: одна засечка на ход пользователя.
        Positioned(
          left: 2,
          top: 12,
          bottom: 12,
          child: TurnRail(
            turnPreviews: [
              for (final i in turns) _turnPreview(widget.controller.messages[i].text),
            ],
            activeIndex: _activeTurnOrdinal.clamp(0, turns.isEmpty ? 0 : turns.length - 1),
            onTapTurn: (ordinal) => _jumpToTurn(turns, ordinal),
          ),
        ),
        NotificationListener<ScrollNotification>(
          onNotification: (notification) {
            if (notification is ScrollUpdateNotification) {
              if ((notification.scrollDelta ?? 0) < -1) {
                widget.controller.isAutoScrollEnabled.value = false;
              }
              _updateActiveTurn(turns);
            }
            return false;
          },
          child: ListView.builder(
            controller: widget.controller.scrollController,
            padding: const EdgeInsets.symmetric(horizontal: 32, vertical: 16),
            itemCount: widget.controller.messages.length + (widget.controller.isRunning.value && (widget.controller.messages.isEmpty || !widget.controller.messages.last.isStreaming) ? 1 : 0),
      itemBuilder: (context, index) {
        if (index >= widget.controller.messages.length) {
          return _buildAgentGeneratingIndicator();
        }
        final msg = widget.controller.messages[index];
        final isUser = msg.chatMessageType == ChatMessageType.user;
        if (isUser) {
          _turnKeys.putIfAbsent(index, () => GlobalKey());
        }

        final messageWidget = Padding(
          padding: const EdgeInsets.only(bottom: 20),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              // Author header
              Row(
                children: [
                  Container(
                    width: 22,
                    height: 22,
                    decoration: BoxDecoration(
                      color: isUser ? (DesktopTheme.isDark ? const Color(0xFF282D37) : const Color(0xFF334155)) : DesktopTheme.accentBrand.withOpacity(0.2),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Center(
                      child: Icon(
                        isUser ? Icons.person : Icons.auto_awesome,
                        size: 13,
                        color: isUser ? Colors.white : DesktopTheme.accentBrand,
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Text(
                    isUser ? 'You' : 'OmnesAgent',
                    style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                  ),
                  if (!isUser) ...[
                    const SizedBox(width: 8),
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                      decoration: BoxDecoration(
                        color: DesktopTheme.bgSurfaceElevated,
                        borderRadius: BorderRadius.circular(4),
                      ),
                      child: Text(
                        widget.controller.activeModel.value,
                        style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted, fontFamily: 'Consolas'),
                      ),
                    ),
                  ],
                  if (isUser) ...[
                    const Spacer(),
                    Tooltip(
                      message: 'Повторить сообщение в диалоговом окне',
                      child: InkWell(
                        onTap: () => widget.controller.repeatMessage(msg),
                        borderRadius: BorderRadius.circular(4),
                        child: Padding(
                          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                          child: Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(Icons.replay, size: 13, color: DesktopTheme.textMuted),
                              const SizedBox(width: 4),
                              Text(
                                'Повторить',
                                style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted, fontWeight: FontWeight.w500),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                    const SizedBox(width: 6),
                    Tooltip(
                      message: 'Откатить диалог и файлы к этому сообщению',
                      child: InkWell(
                        onTap: () => _confirmRollbackToUserMessage(context, msg),
                        borderRadius: BorderRadius.circular(4),
                        child: Container(
                          padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                          decoration: BoxDecoration(
                            color: const Color(0xFFF59E0B).withOpacity(0.12),
                            borderRadius: BorderRadius.circular(4),
                            border: Border.all(color: const Color(0xFFF59E0B).withOpacity(0.35), width: 0.8),
                          ),
                          child: const Row(
                            mainAxisSize: MainAxisSize.min,
                            children: [
                              Icon(Icons.history, size: 12, color: Color(0xFFF59E0B)),
                              SizedBox(width: 4),
                              Text(
                                'Откатить сюда',
                                style: TextStyle(fontSize: 11, color: Color(0xFFF59E0B), fontWeight: FontWeight.bold),
                              ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ],
                ],
              ),
              const SizedBox(height: 8),

              // Message Body Container
              Container(
                width: double.infinity,
                padding: const EdgeInsets.all(16),
                decoration: BoxDecoration(
                  color: isUser ? DesktopTheme.bgSurfaceElevated : DesktopTheme.bgSurface,
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: DesktopTheme.borderSubtle),
                ),
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    // Agent Real-time Action Steps (reading, editing, terminal, AST)
                    if (!isUser)
                      _buildAgentActionSteps(context, msg),

                    // Thinking accordion with auto-collapse
                    if (!isUser)
                      _buildThinkingAccordion(context, msg),

                    _buildMessageContent(context, msg),

                    // Grounding Citations
                    if (!isUser && msg.citations.isNotEmpty)
                      Padding(
                        padding: const EdgeInsets.only(top: 8),
                        child: Wrap(
                          spacing: 6,
                          runSpacing: 6,
                          children: msg.citations
                              .asMap()
                              .entries
                              .map((e) => GroundingCitationBadge(
                                    index: e.key + 1,
                                    citation: e.value,
                                  ))
                              .toList(),
                        ),
                      ),

                    // Error banner with retry button
                    if (msg.isError)
                      Container(
                        margin: const EdgeInsets.only(top: 10),
                        padding: const EdgeInsets.all(12),
                        decoration: BoxDecoration(
                          color: const Color(0xFFEF4444).withOpacity(0.12),
                          borderRadius: BorderRadius.circular(6),
                          border: Border.all(color: const Color(0xFFEF4444).withOpacity(0.4)),
                        ),
                        child: Row(
                          children: [
                            const Icon(Icons.error_outline, size: 16, color: Color(0xFFEF4444)),
                            const SizedBox(width: 10),
                            const Expanded(
                              child: Text(
                                'Произошла ошибка при получении ответа от модели.',
                                style: TextStyle(fontSize: 11.5, color: Color(0xFFEF4444), fontWeight: FontWeight.w500),
                              ),
                            ),
                            ElevatedButton.icon(
                              onPressed: widget.controller.retryLastMessage,
                              icon: const Icon(Icons.refresh, size: 13),
                              label: const Text('Повторить', style: TextStyle(fontSize: 11)),
                              style: ElevatedButton.styleFrom(
                                backgroundColor: const Color(0xFFEF4444),
                                foregroundColor: Colors.white,
                                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                                minimumSize: Size.zero,
                                tapTargetSize: MaterialTapTargetSize.shrinkWrap,
                              ),
                            ),
                          ],
                        ),
                      ),


                    // Detailed File Changes Summary Card (collapsible list of changed files with diff, Review, Open dropdown, and Undo)
                    if (!isUser && msg.filesChangedCount != null && msg.filesChangedCount! > 0)
                      _buildFileChangesCard(context, msg),

                    // Message Reactions Row (shown once response is completed, not while streaming/thinking)
                    if (!isUser && !msg.isStreaming && msg.text.trim().isNotEmpty)
                      _buildMessageReactionsRow(context, msg),

                    // Follow-up Action Chips (1-click suggestions, shown once complete)
                    if (!isUser && !msg.isStreaming && msg.text.trim().isNotEmpty)
                      _buildFollowUpActionChips(context, msg),
                  ],
                ),
              ),
            ],
          ),
        );
        // Ход пользователя помечается ключом для рельсы ходов.
        if (!isUser) return messageWidget;
        return KeyedSubtree(
          key: _turnKeys[index],
          child: messageWidget,
        );
      },
    ),
  ),

  // Floating "Scroll to bottom" button when user scrolled up
  Positioned(
    bottom: 18,
    right: 28,
    child: Obx(() {
      final isScrolledUp = widget.controller.isScrolledUp.value;
      final isRunning = widget.controller.isRunning.value;

      return AnimatedSlide(
        duration: const Duration(milliseconds: 250),
        curve: Curves.easeOutCubic,
        offset: isScrolledUp ? Offset.zero : const Offset(0, 1.5),
        child: AnimatedOpacity(
          duration: const Duration(milliseconds: 200),
          curve: Curves.easeOut,
          opacity: isScrolledUp ? 1.0 : 0.0,
          child: isScrolledUp
              ? Material(
                  color: Colors.transparent,
                  child: InkWell(
                    onTap: widget.controller.scrollToBottomDirect,
                    borderRadius: BorderRadius.circular(20),
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                      decoration: BoxDecoration(
                        color: DesktopTheme.bgSurfaceElevated,
                        borderRadius: BorderRadius.circular(20),
                        border: Border.all(
                          color: isRunning ? DesktopTheme.accentBrand.withOpacity(0.6) : DesktopTheme.borderSubtle,
                          width: 1.2,
                        ),
                        boxShadow: [
                          BoxShadow(
                            color: Colors.black.withOpacity(0.25),
                            blurRadius: 10,
                            offset: const Offset(0, 4),
                          ),
                        ],
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          if (isRunning) ...[
                            Container(
                              width: 7,
                              height: 7,
                              margin: const EdgeInsets.only(right: 6),
                              decoration: const BoxDecoration(
                                color: Color(0xFF10B981),
                                shape: BoxShape.circle,
                              ),
                            ),
                            Text(
                              DesktopI18n.tr('Печатает...', 'Typing...'),
                              style: const TextStyle(
                                fontSize: 11,
                                fontWeight: FontWeight.w600,
                                color: Color(0xFF10B981),
                              ),
                            ),
                            const SizedBox(width: 4),
                          ],
                          Icon(
                            Icons.arrow_downward_rounded,
                            size: 14,
                            color: DesktopTheme.accentCyan,
                          ),
                        ],
                      ),
                    ),
                  ),
                )
              : const SizedBox.shrink(),
        ),
      );
    }),
  ),
],
);
  }

  Widget _buildTerminalBadge() {
    return Container(
      width: 18,
      height: 14,
      margin: const EdgeInsets.only(right: 6),
      decoration: BoxDecoration(
        color: const Color(0xFF161B22),
        borderRadius: BorderRadius.circular(3),
        border: Border.all(color: const Color(0xFF475569), width: 1.1),
      ),
      child: const Center(
        child: Text(
          '>_',
          style: TextStyle(
            fontSize: 8.5,
            fontFamily: 'Consolas',
            fontWeight: FontWeight.w700,
            color: Color(0xFF94A3B8),
            height: 1.0,
          ),
        ),
      ),
    );
  }

  Widget _buildSingleActionRow(
    AgentActionStep step, {
    bool isParentStreaming = true,
    VoidCallback? onToggle,
  }) {
    final Widget iconWidget;
    final String actionLabel;
    Widget? secondaryIcon;
    String displayTitle = step.title;
    final additions = step.additions;

    switch (step.type) {
      case AgentActionType.runningTerminal:
        iconWidget = _buildTerminalBadge();
        actionLabel = 'Terminal';
        if (step.command != null && step.command!.isNotEmpty) {
          displayTitle = step.command!;
        }
        break;
      case AgentActionType.searchingFiles:
        iconWidget = const Padding(
          padding: EdgeInsets.only(right: 6),
          child: Icon(Icons.search, size: 13, color: Color(0xFF94A3B8)),
        );
        actionLabel = 'Search';
        break;
      case AgentActionType.readingFile:
        iconWidget = const Padding(
          padding: EdgeInsets.only(right: 6),
          child: Icon(Icons.search, size: 13, color: Color(0xFF94A3B8)),
        );
        actionLabel = 'Read';
        secondaryIcon = const Padding(
          padding: EdgeInsets.only(right: 6),
          child: Icon(FontAwesomeIcons.codeBranch, size: 10, color: Color(0xFF38BDF8)),
        );
        if (step.filePath != null && step.filePath!.isNotEmpty) {
          displayTitle = step.filePath!.split(RegExp(r'[\\/]')).last;
        }
        break;
      case AgentActionType.editingFile:
        iconWidget = const Padding(
          padding: EdgeInsets.only(right: 6),
          child: Icon(Icons.edit_outlined, size: 13, color: Color(0xFF94A3B8)),
        );
        actionLabel = 'Edit';
        secondaryIcon = const Padding(
          padding: EdgeInsets.only(right: 6),
          child: Icon(FontAwesomeIcons.codeBranch, size: 10, color: Color(0xFF38BDF8)),
        );
        if (step.filePath != null && step.filePath!.isNotEmpty) {
          displayTitle = step.filePath!.split(RegExp(r'[\\/]')).last;
        }
        break;
      case AgentActionType.analyzingCode:
        iconWidget = const Padding(
          padding: EdgeInsets.only(right: 6),
          child: Icon(Icons.psychology_outlined, size: 13, color: Color(0xFFA78BFA)),
        );
        actionLabel = 'Thought';
        break;
    }

    return InkWell(
      onTap: onToggle,
      borderRadius: BorderRadius.circular(4),
      child: Padding(
        padding: const EdgeInsets.symmetric(vertical: 3.5, horizontal: 2),
        child: Row(
          children: [
            iconWidget,
            Text(
              '$actionLabel ',
              style: const TextStyle(
                fontSize: 12,
                fontWeight: FontWeight.w600,
                color: Color(0xFF94A3B8),
              ),
            ),
            if (secondaryIcon != null) secondaryIcon,
            Expanded(
              child: Text(
                displayTitle,
                style: TextStyle(
                  fontSize: 12,
                  fontFamily: 'Consolas',
                  color: (step.type == AgentActionType.editingFile || step.type == AgentActionType.readingFile)
                      ? const Color(0xFFCBD5E1)
                      : const Color(0xFF64748B),
                ),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            if (additions != null && additions > 0) ...[
              const SizedBox(width: 6),
              Text(
                '+$additions',
                style: const TextStyle(
                  fontSize: 11,
                  fontFamily: 'Consolas',
                  fontWeight: FontWeight.w600,
                  color: Color(0xFF10B981),
                ),
              ),
            ],
            if (step.isError || (step.failureReason != null && step.failureReason!.isNotEmpty)) ...[
              const SizedBox(width: 6),
              Text(
                step.failureReason ?? 'Failed',
                style: const TextStyle(
                  fontSize: 11,
                  fontWeight: FontWeight.w600,
                  color: Color(0xFFEF4444),
                  decoration: TextDecoration.underline,
                  decorationStyle: TextDecorationStyle.dotted,
                ),
              ),
            ],
            if (step.isRunning && isParentStreaming) ...[
              const SizedBox(width: 6),
              const SizedBox(
                width: 10,
                height: 10,
                child: CircularProgressIndicator(strokeWidth: 1.5, color: DesktopTheme.accentBrand),
              ),
            ] else ...[
              const SizedBox(width: 6),
              Icon(
                step.isExpanded ? Icons.keyboard_arrow_down : Icons.chevron_right,
                size: 14,
                color: const Color(0xFF64748B),
              ),
            ],
          ],
        ),
      ),
    );
  }

  Widget _buildActionStepDetails(String details) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(8),
      margin: const EdgeInsets.fromLTRB(20, 2, 8, 6),
      decoration: BoxDecoration(
        color: const Color(0xFF0D1117),
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: const Color(0xFF30363D), width: 0.8),
      ),
      child: SelectableText(
        details,
        style: const TextStyle(
          fontSize: 11,
          fontFamily: 'Consolas',
          color: Color(0xFF8B949E),
          height: 1.35,
        ),
      ),
    );
  }



  Widget _buildTodoBlockWidget(BuildContext context, TodoBlockData block, {VoidCallback? onToggle}) {
    return Container(
      margin: const EdgeInsets.symmetric(vertical: 8),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          // Header
          InkWell(
            onTap: onToggle,
            borderRadius: BorderRadius.circular(6),
            child: Padding(
              padding: const EdgeInsets.symmetric(vertical: 4, horizontal: 2),
              child: Row(
                children: [
                  const Icon(Icons.checklist_rounded, size: 15, color: Color(0xFF94A3B8)),
                  const SizedBox(width: 6),
                  const Text(
                    'Todo',
                    style: TextStyle(
                      fontSize: 12.5,
                      fontWeight: FontWeight.w600,
                      color: Color(0xFFCBD5E1),
                    ),
                  ),
                  const SizedBox(width: 8),
                  Expanded(
                    child: Text(
                      block.title,
                      style: const TextStyle(
                        fontSize: 12,
                        color: Color(0xFF94A3B8),
                      ),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  const SizedBox(width: 8),
                  Text(
                    '${block.completedCount}/${block.totalCount}',
                    style: const TextStyle(
                      fontSize: 12,
                      fontFamily: 'Consolas',
                      color: Color(0xFF64748B),
                    ),
                  ),
                  const SizedBox(width: 4),
                  Icon(
                    block.isExpanded ? Icons.keyboard_arrow_down : Icons.chevron_right,
                    size: 14,
                    color: const Color(0xFF64748B),
                  ),
                ],
              ),
            ),
          ),

          // Expanded box
          if (block.isExpanded)
            Container(
              margin: const EdgeInsets.only(top: 4, bottom: 6),
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              decoration: BoxDecoration(
                color: const Color(0xFF16181D),
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: const Color(0xFF282D37), width: 0.9),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: block.items.map((item) {
                  final isDone = item.status == TodoTaskStatus.completed;
                  final isRunning = item.status == TodoTaskStatus.running;

                  return Padding(
                    padding: const EdgeInsets.symmetric(vertical: 4),
                    child: Row(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        if (isDone) ...[
                          const Padding(
                            padding: EdgeInsets.only(top: 1),
                            child: Icon(Icons.check_circle_outline, size: 15, color: Color(0xFF10B981)),
                          ),
                          const SizedBox(width: 9),
                          Expanded(
                            child: Text(
                              item.title,
                              style: const TextStyle(
                                fontSize: 12,
                                color: Color(0xFF7E8694),
                                height: 1.3,
                              ),
                            ),
                          ),
                        ] else if (isRunning) ...[
                          Padding(
                            padding: const EdgeInsets.only(top: 1),
                            child: Text(
                              '->',
                              style: TextStyle(
                                fontSize: 13,
                                fontWeight: FontWeight.bold,
                                color: DesktopTheme.textPrimary,
                                fontFamily: 'Consolas',
                              ),
                            ),
                          ),
                          const SizedBox(width: 9),
                          Expanded(
                            child: Text(
                              item.title,
                              style: TextStyle(
                                fontSize: 12,
                                fontWeight: FontWeight.w500,
                                color: DesktopTheme.textPrimary,
                                height: 1.3,
                              ),
                            ),
                          ),
                        ] else ...[
                          const Padding(
                            padding: EdgeInsets.only(top: 1),
                            child: Icon(Icons.circle_outlined, size: 14, color: Color(0xFF475569)),
                          ),
                          const SizedBox(width: 9),
                          Expanded(
                            child: Text(
                              item.title,
                              style: const TextStyle(
                                fontSize: 12,
                                color: Color(0xFF94A3B8),
                                height: 1.3,
                              ),
                            ),
                          ),
                        ],
                      ],
                    ),
                  );
                }).toList(),
              ),
            ),
        ],
      ),
    );
  }

  Widget _buildAgentActionSteps(BuildContext context, ChatMessage msg) {
    if (msg.steps.isEmpty) return const SizedBox.shrink();

    return StatefulBuilder(
      builder: (context, setStepState) {
        return Container(
          margin: const EdgeInsets.only(bottom: 8),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: msg.steps.map((step) {
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  _buildSingleActionRow(
                    step,
                    isParentStreaming: msg.isStreaming,
                    onToggle: () {
                      setStepState(() => step.isExpanded = !step.isExpanded);
                    },
                  ),
                  if (step.isExpanded && step.details != null && step.details!.isNotEmpty)
                    _buildActionStepDetails(step.details!),
                ],
              );
            }).toList(),
          ),
        );
      },
    );
  }

  Widget _buildFileChangesCard(BuildContext context, ChatMessage msg) {
    final filesCount = msg.filesChangedCount ?? 0;
    final additions = msg.additions ?? 0;
    final deletions = msg.deletions ?? 0;
    final rawList = msg.metadata?['changed_files'];
    final List<Map<String, dynamic>> changedFiles = rawList is List
        ? rawList.map((e) => Map<String, dynamic>.from(e as Map)).toList()
        : [];

    final isExpanded = msg.metadata?['is_changed_files_expanded'] != false;

    return Container(
      margin: const EdgeInsets.only(top: 12, bottom: 6),
      decoration: BoxDecoration(
        color: DesktopTheme.isDark ? const Color(0xFF16181D) : const Color(0xFFF8FAFC),
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: DesktopTheme.borderSubtle, width: 1.0),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withOpacity(DesktopTheme.isDark ? 0.35 : 0.08),
            blurRadius: 10,
            offset: const Offset(0, 3),
          ),
        ],
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        mainAxisSize: MainAxisSize.min,
        children: [
          // Header: [ ⌄ 9 files changed +166 -11 ] ... [ ↶ Undo ]
          Padding(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
            child: Row(
              children: [
                InkWell(
                  onTap: () {
                    setState(() {
                      msg.metadata = {
                        ...?msg.metadata,
                        'is_changed_files_expanded': !isExpanded,
                      };
                    });
                  },
                  borderRadius: BorderRadius.circular(4),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(vertical: 2, horizontal: 2),
                    child: Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(
                          isExpanded ? Icons.keyboard_arrow_down : Icons.keyboard_arrow_right,
                          size: 18,
                          color: const Color(0xFF94A3B8),
                        ),
                        const SizedBox(width: 6),
                        Text(
                          '$filesCount ${filesCount == 1 ? "file" : "files"} changed',
                          style: TextStyle(
                            fontSize: 13,
                            fontWeight: FontWeight.bold,
                            color: DesktopTheme.textPrimary,
                          ),
                        ),
                        const SizedBox(width: 8),
                        Text(
                          '+$additions',
                          style: const TextStyle(
                            fontSize: 12.5,
                            fontFamily: 'Consolas',
                            fontWeight: FontWeight.bold,
                            color: Color(0xFF10B981),
                          ),
                        ),
                        const SizedBox(width: 6),
                        Text(
                          '-$deletions',
                          style: const TextStyle(
                            fontSize: 12.5,
                            fontFamily: 'Consolas',
                            fontWeight: FontWeight.bold,
                            color: Color(0xFFEF4444),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
                const Spacer(),
                Tooltip(
                  message: DesktopI18n.tr('Откатить изменения файлов этого хода', 'Rollback changed files for this turn'),
                  child: InkWell(
                    onTap: () => _confirmRollbackToUserMessage(context, msg),
                    borderRadius: BorderRadius.circular(4),
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Icon(Icons.undo, size: 14, color: DesktopTheme.textMuted),
                          const SizedBox(width: 5),
                          Text(
                            'Undo',
                            style: TextStyle(
                              fontSize: 12,
                              color: DesktopTheme.textSecondary,
                              fontWeight: FontWeight.w500,
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ],
            ),
          ),

          // File List when expanded
          if (isExpanded && changedFiles.isNotEmpty) ...[
            Divider(height: 1, color: DesktopTheme.borderSubtle),
            Padding(
              padding: const EdgeInsets.symmetric(vertical: 6),
              child: ListView.separated(
                shrinkWrap: true,
                physics: const NeverScrollableScrollPhysics(),
                itemCount: changedFiles.length,
                separatorBuilder: (_, __) => const SizedBox(height: 2),
                itemBuilder: (context, idx) {
                  final f = changedFiles[idx];
                  final name = f['name']?.toString() ?? '';
                  final dir = f['dir']?.toString() ?? '';
                  final relPath = f['path']?.toString() ?? name;
                  final ins = (f['additions'] as int?) ?? 0;
                  final del = (f['deletions'] as int?) ?? 0;

                  return Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 4),
                    child: Row(
                      children: [
                        // Language/Extension Badge (php, py, dart, md, rs, etc.)
                        _buildFileExtBadge(name),
                        const SizedBox(width: 10),

                        // File name & dir
                        Expanded(
                          child: Row(
                            children: [
                              Text(
                                name,
                                style: TextStyle(
                                  fontSize: 12,
                                  fontWeight: FontWeight.w600,
                                  fontFamily: 'Consolas',
                                  color: DesktopTheme.textPrimary,
                                ),
                              ),
                              if (dir.isNotEmpty) ...[
                                const SizedBox(width: 8),
                                Flexible(
                                  child: Text(
                                    dir,
                                    style: TextStyle(
                                      fontSize: 11,
                                      fontFamily: 'Consolas',
                                      color: DesktopTheme.textMuted,
                                    ),
                                    overflow: TextOverflow.ellipsis,
                                  ),
                                ),
                              ],
                            ],
                          ),
                        ),

                        // Diff stats: +X -Y
                        if (ins > 0)
                          Text(
                            '+$ins',
                            style: const TextStyle(
                              fontSize: 11.5,
                              fontFamily: 'Consolas',
                              fontWeight: FontWeight.bold,
                              color: Color(0xFF10B981),
                            ),
                          ),
                        if (del > 0) ...[
                          const SizedBox(width: 5),
                          Text(
                            '-$del',
                            style: const TextStyle(
                              fontSize: 11.5,
                              fontFamily: 'Consolas',
                              fontWeight: FontWeight.bold,
                              color: Color(0xFFEF4444),
                            ),
                          ),
                        ],
                        const SizedBox(width: 12),

                        // Review button
                        Tooltip(
                          message: DesktopI18n.tr('Просмотреть diff в инспекторе', 'Review diff in inspector'),
                          child: InkWell(
                            onTap: () {
                              widget.controller.openProjectFile(relPath);
                              widget.onReviewChanges?.call();
                            },
                            borderRadius: BorderRadius.circular(4),
                            child: Container(
                              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                              decoration: BoxDecoration(
                                color: DesktopTheme.isDark ? const Color(0xFF222732) : const Color(0xFFE2E8F0),
                                borderRadius: BorderRadius.circular(4),
                                border: Border.all(color: DesktopTheme.borderSubtle),
                              ),
                              child: Text(
                                'Review',
                                style: TextStyle(
                                  fontSize: 11,
                                  fontWeight: FontWeight.w500,
                                  color: DesktopTheme.textPrimary,
                                ),
                              ),
                            ),
                          ),
                        ),
                        const SizedBox(width: 6),

                        // Open ⌄ dropdown menu
                        Builder(
                          builder: (btnCtx) => InkWell(
                            onTap: () async {
                              final action = await _showAnchoredCyberMenu<String>(
                                buttonContext: btnCtx,
                                minWidth: 200,
                                items: [
                                  PopupMenuItem(
                                    value: 'editor',
                                    height: 32,
                                    child: Row(
                                      children: [
                                        Icon(Icons.edit_note, size: 14, color: DesktopTheme.accentCyan),
                                        const SizedBox(width: 8),
                                        Text(DesktopI18n.tr('Открыть в ADE Editor', 'Open in ADE Editor'), style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary)),
                                      ],
                                    ),
                                  ),
                                  PopupMenuItem(
                                    value: 'explorer',
                                    height: 32,
                                    child: Row(
                                      children: [
                                        Icon(Icons.folder_open, size: 14, color: DesktopTheme.textSecondary),
                                        const SizedBox(width: 8),
                                        Text(DesktopI18n.tr('Показать в Проводнике', 'Show in Explorer'), style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary)),
                                      ],
                                    ),
                                  ),
                                  PopupMenuItem(
                                    value: 'copy',
                                    height: 32,
                                    child: Row(
                                      children: [
                                        Icon(Icons.copy, size: 14, color: DesktopTheme.textSecondary),
                                        const SizedBox(width: 8),
                                        Text(DesktopI18n.tr('Скопировать путь', 'Copy path'), style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary)),
                                      ],
                                    ),
                                  ),
                                ],
                              );
                              if (action == 'editor') {
                                widget.controller.openProjectFile(relPath);
                                widget.onReviewChanges?.call();
                              } else if (action == 'explorer') {
                                widget.controller.showFileInExplorer(relPath);
                              } else if (action == 'copy') {
                                Clipboard.setData(ClipboardData(text: relPath));
                              }
                            },
                            borderRadius: BorderRadius.circular(4),
                            child: Container(
                              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                              decoration: BoxDecoration(
                                color: DesktopTheme.isDark ? const Color(0xFF222732) : const Color(0xFFE2E8F0),
                                borderRadius: BorderRadius.circular(4),
                                border: Border.all(color: DesktopTheme.borderSubtle),
                              ),
                              child: Row(
                                mainAxisSize: MainAxisSize.min,
                                children: [
                                  Text(
                                    'Open',
                                    style: TextStyle(
                                      fontSize: 11,
                                      fontWeight: FontWeight.w500,
                                      color: DesktopTheme.textPrimary,
                                    ),
                                  ),
                                  const SizedBox(width: 2),
                                  Icon(Icons.keyboard_arrow_down, size: 12, color: DesktopTheme.textMuted),
                                ],
                              ),
                            ),
                          ),
                        ),
                      ],
                    ),
                  );
                },
              ),
            ),
          ],
        ],
      ),
    );
  }

  Widget _buildFileExtBadge(String filename) {
    final ext = filename.contains('.') ? filename.split('.').last.toLowerCase() : '';
    Color color = const Color(0xFF94A3B8);
    Color bg = const Color(0xFF334155).withOpacity(0.3);

    if (ext == 'php') {
      color = const Color(0xFF60A5FA);
      bg = const Color(0xFF2563EB).withOpacity(0.2);
    } else if (ext == 'py') {
      color = const Color(0xFFFBBF24);
      bg = const Color(0xFFD97706).withOpacity(0.2);
    } else if (ext == 'dart') {
      color = DesktopTheme.accentBrand;
      bg = DesktopTheme.accentBrand.withOpacity(0.2);
    } else if (ext == 'rs') {
      color = const Color(0xFFF97316);
      bg = const Color(0xFFEA580C).withOpacity(0.2);
    } else if (ext == 'md' || ext == 'txt') {
      color = const Color(0xFF38BDF8);
      bg = const Color(0xFF0284C7).withOpacity(0.2);
    } else if (ext == 'js' || ext == 'ts') {
      color = const Color(0xFFFACC15);
      bg = const Color(0xFFCA8A04).withOpacity(0.2);
    }

    return Container(
      width: 28,
      height: 18,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: bg,
        borderRadius: BorderRadius.circular(4),
        border: Border.all(color: color.withOpacity(0.4), width: 0.8),
      ),
      child: Text(
        ext.isEmpty ? 'file' : ext,
        style: TextStyle(
          fontSize: 9,
          fontWeight: FontWeight.bold,
          fontFamily: 'Consolas',
          color: color,
        ),
      ),
    );
  }

  Widget _buildThinkingAccordion(BuildContext context, ChatMessage msg) {
    if (msg.thinking == null || msg.thinking!.trim().isEmpty) {
      return const SizedBox.shrink();
    }
    final isStreamingThinking = msg.isStreaming && !msg.isThinkingFinished;
    return Padding(
      padding: const EdgeInsets.only(bottom: 12),
      child: ThinkingAccordion(
        thinkingContent: msg.thinking!,
        isThinking: isStreamingThinking,
        elapsedSeconds: msg.thinkingSeconds,
        thinkingLabel: DesktopI18n.tr('Ход мыслей агента', "Agent's train of thought"),
        activeThinkingLabel: DesktopI18n.tr('DeepThink: размышляет', 'DeepThink: thinking'),
        durationSuffix: DesktopI18n.tr('сек', 's'),
        placeholderText: DesktopI18n.tr('Формирование цепочки рассуждений...', 'Formulating reasoning chain...'),
      ),
    );
  }

  Widget _buildArtifactCard(
    BuildContext context, {
    required String lang,
    required String? filePath,
    required String codeBody,
  }) {
    final linesCount = codeBody.split('\n').length;
    final displayName = filePath ?? (lang == 'text' ? DesktopI18n.tr('Текстовый файл', 'Text file') : DesktopI18n.tr('Сниппет .$lang', 'Snippet .$lang'));

    IconData fileIcon = Icons.insert_drive_file_outlined;
    Color iconColor = DesktopTheme.accentBrand;

    final lower = (filePath ?? lang).toLowerCase();
    if (lower.contains('dart') || lower.endsWith('.dart')) {
      fileIcon = Icons.flutter_dash;
      iconColor = const Color(0xFF02569B);
    } else if (lower.contains('rust') || lower.endsWith('.rs')) {
      fileIcon = Icons.settings_suggest_outlined;
      iconColor = const Color(0xFFDEA584);
    } else if (lower.contains('py') || lower.endsWith('.py')) {
      fileIcon = Icons.terminal;
      iconColor = const Color(0xFF3776AB);
    } else if (lower.contains('json') || lower.endsWith('.json') || lower.contains('yaml') || lower.contains('toml')) {
      fileIcon = Icons.data_object;
      iconColor = const Color(0xFF10B981);
    } else if (lower.contains('md') || lower.endsWith('.md')) {
      fileIcon = Icons.article_outlined;
      iconColor = const Color(0xFF38BDF8);
    } else if (lower.contains('html') || lower.contains('css') || lower.contains('js') || lower.contains('ts')) {
      fileIcon = Icons.web;
      iconColor = const Color(0xFFF59E0B);
    }

    return Container(
      margin: const EdgeInsets.symmetric(vertical: 8),
      decoration: BoxDecoration(
        color: DesktopTheme.isDark ? const Color(0xFF14171F) : const Color(0xFFF1F5F9),
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 7),
            decoration: BoxDecoration(
              color: DesktopTheme.isDark ? const Color(0xFF1B1E28) : const Color(0xFFE2E8F0),
              borderRadius: const BorderRadius.vertical(top: Radius.circular(7)),
            ),
            child: Row(
              children: [
                Icon(fileIcon, size: 15, color: iconColor),
                const SizedBox(width: 8),
                Expanded(
                  child: Row(
                    children: [
                      Flexible(
                        child: Text(
                          displayName,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: TextStyle(
                            fontSize: 12,
                            fontFamily: 'Consolas',
                            fontWeight: FontWeight.bold,
                            color: DesktopTheme.textPrimary,
                          ),
                        ),
                      ),
                      const SizedBox(width: 8),
                      Container(
                        padding: const EdgeInsets.symmetric(horizontal: 5, vertical: 1),
                        decoration: BoxDecoration(
                          color: DesktopTheme.bgCanvas,
                          borderRadius: BorderRadius.circular(3),
                        ),
                        child: Text(
                          '$lang · $linesCount строк',
                          style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted, fontFamily: 'Consolas'),
                        ),
                      ),
                    ],
                  ),
                ),
                InkWell(
                  onTap: () {
                    widget.controller.openProjectFile(filePath ?? 'artifact.$lang', codeBody);
                    widget.onOpenCanvas?.call();
                    ScaffoldMessenger.of(context).showSnackBar(
                      SnackBar(
                        content: Text('Файл "$displayName" открыт в Холсте'),
                        duration: const Duration(seconds: 2),
                      ),
                    );
                  },
                  borderRadius: BorderRadius.circular(4),
                  child: Container(
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                    decoration: BoxDecoration(
                      color: DesktopTheme.accentBrand.withOpacity(0.12),
                      borderRadius: BorderRadius.circular(4),
                      border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.3)),
                    ),
                    child: const Row(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Icon(Icons.view_quilt_outlined, size: 12, color: DesktopTheme.accentBrand),
                        SizedBox(width: 4),
                        Text(
                          'Открыть в Холсте',
                          style: TextStyle(fontSize: 10.5, fontWeight: FontWeight.bold, color: DesktopTheme.accentBrand),
                        ),
                      ],
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                Tooltip(
                  message: DesktopI18n.copy,
                  child: InkWell(
                    onTap: () {
                      Clipboard.setData(ClipboardData(text: codeBody));
                      ScaffoldMessenger.of(context).showSnackBar(
                        SnackBar(content: Text(DesktopI18n.commandCopied), duration: const Duration(seconds: 1)),
                      );
                    },
                    borderRadius: BorderRadius.circular(4),
                    child: Padding(
                      padding: const EdgeInsets.all(3),
                      child: Icon(Icons.copy, size: 14, color: DesktopTheme.textMuted),
                    ),
                  ),
                ),
                if (['bash', 'sh', 'zsh', 'shell', 'powershell', 'ps1', 'cmd', 'bat', 'terminal', 'console'].contains(lang.toLowerCase())) ...[
                  const SizedBox(width: 6),
                  Tooltip(
                    message: 'Выполнить в терминале',
                    child: InkWell(
                      onTap: () {
                        widget.controller.isTerminalOpen.value = true;
                        widget.controller.executeTerminalCommand(codeBody.trim());
                        widget.onToggleTerminal?.call();
                      },
                      borderRadius: BorderRadius.circular(4),
                      child: const Padding(
                        padding: EdgeInsets.all(3),
                        child: Icon(Icons.play_arrow_outlined, size: 17, color: DesktopTheme.accentBrand),
                      ),
                    ),
                  ),
                ],
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.all(12),
            child: SelectableText(
              codeBody,
              style: TextStyle(
                fontSize: 12,
                fontFamily: 'Consolas',
                height: 1.4,
                color: DesktopTheme.isDark ? const Color(0xFFE2E8F0) : const Color(0xFF0F172A),
              ),
            ),
          ),
        ],
      ),
    );
  }

  // ==========================================
  // FULL MARKDOWN RENDERER WITH INLINE FORMATTING
  // ==========================================
  Widget _buildFormattedMarkdown(BuildContext context, String rawText) {
    final lines = rawText.split('\n');
    final widgets = <Widget>[];

    for (int i = 0; i < lines.length; i++) {
      final line = lines[i];
      final trimmed = line.trim();

      if (trimmed.isEmpty) {
        widgets.add(const SizedBox(height: 6));
        continue;
      }

      // Markdown Table Detection (GFM Tables: | Header | Header | followed by |---|---|)
      if ((trimmed.startsWith('|') || (trimmed.contains('|') && !trimmed.startsWith('#'))) && i + 1 < lines.length) {
        final nextTrimmed = lines[i + 1].trim();
        if (RegExp(r'^\s*\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)+\|?\s*$').hasMatch(nextTrimmed)) {
          final tableLines = <String>[line, lines[i + 1]];
          i += 2;
          while (i < lines.length) {
            final rowTrim = lines[i].trim();
            if (rowTrim.contains('|') && !rowTrim.startsWith('#') && rowTrim.isNotEmpty) {
              tableLines.add(lines[i]);
              i++;
            } else {
              break;
            }
          }
          i--; // Step back so loop increment aligns
          widgets.add(_buildMarkdownTable(tableLines));
          continue;
        }
      }

      // H1: # Title
      if (line.startsWith('# ')) {
        widgets.add(Padding(
          padding: const EdgeInsets.only(top: 14, bottom: 6),
          child: SelectableText(
            line.substring(2).trim(),
            style: TextStyle(fontSize: 17, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary, height: 1.3),
          ),
        ));
      }
      // H2: ## Title
      else if (line.startsWith('## ')) {
        widgets.add(Padding(
          padding: const EdgeInsets.only(top: 12, bottom: 5),
          child: Row(
            children: [
              Container(
                width: 3,
                height: 14,
                margin: const EdgeInsets.only(right: 7),
                decoration: BoxDecoration(color: DesktopTheme.accentBrand, borderRadius: BorderRadius.circular(2)),
              ),
              Expanded(
                child: SelectableText(
                  line.substring(3).trim(),
                  style: const TextStyle(fontSize: 14.5, fontWeight: FontWeight.bold, color: Color(0xFF38BDF8), height: 1.3),
                ),
              ),
            ],
          ),
        ));
      }
      // H3: ### Title
      else if (line.startsWith('### ')) {
        widgets.add(Padding(
          padding: const EdgeInsets.only(top: 10, bottom: 4),
          child: SelectableText(
            line.substring(4).trim(),
            style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary, height: 1.3),
          ),
        ));
      }
      // H4: #### Title
      else if (line.startsWith('#### ')) {
        widgets.add(Padding(
          padding: const EdgeInsets.only(top: 8, bottom: 3),
          child: SelectableText(
            line.substring(5).trim(),
            style: const TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, color: Color(0xFF94A3B8), height: 1.3),
          ),
        ));
      }
      // Horizontal Rule: ---, ***, ___
      else if (RegExp(r'^[-*_]{3,}$').hasMatch(trimmed)) {
        widgets.add(Divider(height: 16, thickness: 0.8, color: DesktopTheme.borderSubtle));
      }
      // Blockquote: > text
      else if (line.startsWith('> ')) {
        widgets.add(Container(
          margin: const EdgeInsets.symmetric(vertical: 4),
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
          decoration: BoxDecoration(
            color: const Color(0xFF16181D),
            borderRadius: BorderRadius.circular(4),
            border: const Border(left: BorderSide(color: DesktopTheme.accentBrand, width: 3)),
          ),
          child: _buildRichInlineText(line.substring(2).trim(), isItalic: true),
        ));
      }
      // Bullet list item: - item or * item
      else if (RegExp(r'^\s*[-*+]\s+').hasMatch(line)) {
        final itemText = line.replaceFirst(RegExp(r'^\s*[-*+]\s+'), '');
        widgets.add(Padding(
          padding: const EdgeInsets.only(left: 4, top: 2, bottom: 2),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Container(
                margin: const EdgeInsets.only(top: 7, right: 8),
                width: 4.5,
                height: 4.5,
                decoration: const BoxDecoration(color: DesktopTheme.accentBrand, shape: BoxShape.circle),
              ),
              Expanded(child: _buildRichInlineText(itemText)),
            ],
          ),
        ));
      }
      // Numbered list item: 1. item
      else if (RegExp(r'^\s*\d+\.\s+').hasMatch(line)) {
        final match = RegExp(r'^\s*(\d+\.)\s+(.*)$').firstMatch(line);
        final numPrefix = match?.group(1) ?? '• ';
        final itemText = match?.group(2) ?? line;
        widgets.add(Padding(
          padding: const EdgeInsets.only(left: 4, top: 2, bottom: 2),
          child: Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                numPrefix,
                style: const TextStyle(fontSize: 12.5, fontFamily: 'Consolas', fontWeight: FontWeight.bold, color: DesktopTheme.accentBrand),
              ),
              const SizedBox(width: 6),
              Expanded(child: _buildRichInlineText(itemText)),
            ],
          ),
        ));
      }
      // Regular paragraph
      else {
        widgets.add(Padding(
          padding: const EdgeInsets.symmetric(vertical: 2),
          child: _buildRichInlineText(line),
        ));
      }
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: widgets,
    );
  }

  /// Helper parser for a table row into cells
  List<String> _parseTableRow(String line) {
    String trimmed = line.trim();
    if (trimmed.startsWith('|')) trimmed = trimmed.substring(1);
    if (trimmed.endsWith('|')) trimmed = trimmed.substring(0, trimmed.length - 1);
    return trimmed.split('|').map((c) => c.trim()).toList();
  }

  /// Helper parser for table column alignments (:---, :---:, ---:)
  List<Alignment> _parseTableAlignments(String sepLine, int colCount) {
    final cells = _parseTableRow(sepLine);
    final alignments = <Alignment>[];
    for (int i = 0; i < colCount; i++) {
      if (i < cells.length) {
        final c = cells[i];
        final left = c.startsWith(':');
        final right = c.endsWith(':');
        if (left && right) {
          alignments.add(Alignment.center);
        } else if (right) {
          alignments.add(Alignment.centerRight);
        } else {
          alignments.add(Alignment.centerLeft);
        }
      } else {
        alignments.add(Alignment.centerLeft);
      }
    }
    return alignments;
  }

  /// Builds a cyber-styled, horizontally scrollable Markdown table
  Widget _buildMarkdownTable(List<String> tableLines) {
    if (tableLines.length < 2) return const SizedBox.shrink();

    final headerCells = _parseTableRow(tableLines[0]);
    if (headerCells.isEmpty) return const SizedBox.shrink();

    final alignments = _parseTableAlignments(tableLines[1], headerCells.length);

    final dataRows = <List<String>>[];
    for (int r = 2; r < tableLines.length; r++) {
      final cells = _parseTableRow(tableLines[r]);
      if (cells.isNotEmpty) {
        dataRows.add(cells);
      }
    }

    return Container(
      margin: const EdgeInsets.symmetric(vertical: 8),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurface,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: DesktopTheme.borderSubtle, width: 1.0),
        boxShadow: [
          BoxShadow(
            color: Colors.black.withOpacity(DesktopTheme.isDark ? 0.25 : 0.05),
            blurRadius: 8,
            offset: const Offset(0, 2),
          ),
        ],
      ),
      clipBehavior: Clip.antiAlias,
      child: SingleChildScrollView(
        scrollDirection: Axis.horizontal,
        child: Table(
          defaultColumnWidth: const IntrinsicColumnWidth(),
          children: [
            // Header Row
            TableRow(
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                border: Border(bottom: BorderSide(color: DesktopTheme.borderSubtle, width: 1.0)),
              ),
              children: [
                for (int c = 0; c < headerCells.length; c++)
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                    alignment: alignments[c],
                    child: Text(
                      headerCells[c],
                      style: TextStyle(
                        fontSize: 12,
                        fontWeight: FontWeight.w600,
                        color: DesktopTheme.textPrimary,
                      ),
                    ),
                  ),
              ],
            ),
            // Data Rows (with zebra striping)
            for (int r = 0; r < dataRows.length; r++)
              TableRow(
                decoration: BoxDecoration(
                  color: r % 2 == 1
                      ? DesktopTheme.bgSurfaceElevated.withOpacity(0.35)
                      : Colors.transparent,
                  border: Border(
                    bottom: r < dataRows.length - 1
                        ? BorderSide(color: DesktopTheme.borderSubtle.withOpacity(0.5), width: 0.8)
                        : BorderSide.none,
                  ),
                ),
                children: [
                  for (int c = 0; c < headerCells.length; c++)
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 7),
                      alignment: c < alignments.length ? alignments[c] : Alignment.centerLeft,
                      child: _buildRichInlineText(
                        c < dataRows[r].length ? dataRows[r][c] : '',
                      ),
                    ),
                ],
              ),
          ],
        ),
      ),
    );
  }

  /// Parses inline markdown (bold, italic, code, link, strikethrough)
  Widget _buildRichInlineText(String text, {bool isItalic = false}) {
    final spans = <InlineSpan>[];
    final reg = RegExp(r'(\*\*[^*]+\*\*|\*[^*]+\*|`[^`]+`|~~[^~]+~~|\[[^\]]+\]\([^)]+\))');
    int lastIndex = 0;

    for (final match in reg.allMatches(text)) {
      if (match.start > lastIndex) {
        spans.add(TextSpan(
          text: text.substring(lastIndex, match.start),
          style: TextStyle(
            fontSize: 13,
            height: 1.5,
            fontStyle: isItalic ? FontStyle.italic : FontStyle.normal,
            color: DesktopTheme.textPrimary,
          ),
        ));
      }

      final matchedStr = match.group(0)!;
      // Bold: **text**
      if (matchedStr.startsWith('**') && matchedStr.endsWith('**')) {
        final inner = matchedStr.substring(2, matchedStr.length - 2);
        spans.add(TextSpan(
          text: inner,
          style: TextStyle(fontSize: 13, height: 1.5, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
        ));
      }
      // Italic: *text*
      else if (matchedStr.startsWith('*') && matchedStr.endsWith('*')) {
        final inner = matchedStr.substring(1, matchedStr.length - 1);
        spans.add(TextSpan(
          text: inner,
          style: TextStyle(fontSize: 13, height: 1.5, fontStyle: FontStyle.italic, color: DesktopTheme.textSecondary),
        ));
      }
      // Inline Code: `code`
      else if (matchedStr.startsWith('`') && matchedStr.endsWith('`')) {
        final inner = matchedStr.substring(1, matchedStr.length - 1);
        spans.add(TextSpan(
          text: ' $inner ',
          style: TextStyle(
            fontSize: 12,
            fontFamily: 'Consolas',
            color: const Color(0xFF38BDF8),
            backgroundColor: DesktopTheme.isDark ? const Color(0xFF1E222B) : const Color(0xFFE2E8F0),
          ),
        ));
      }
      // Strikethrough: ~~text~~
      else if (matchedStr.startsWith('~~') && matchedStr.endsWith('~~')) {
        final inner = matchedStr.substring(2, matchedStr.length - 2);
        spans.add(TextSpan(
          text: inner,
          style: const TextStyle(fontSize: 13, height: 1.5, decoration: TextDecoration.lineThrough, color: Color(0xFF64748B)),
        ));
      }
      // Link: [title](url)
      else if (matchedStr.startsWith('[') && matchedStr.contains('](')) {
        final title = matchedStr.substring(1, matchedStr.indexOf(']('));
        spans.add(TextSpan(
          text: title,
          style: const TextStyle(fontSize: 13, height: 1.5, color: DesktopTheme.accentBrand, decoration: TextDecoration.underline),
        ));
      }

      lastIndex = match.end;
    }

    if (lastIndex < text.length) {
      spans.add(TextSpan(
        text: text.substring(lastIndex),
        style: TextStyle(
          fontSize: 13,
          height: 1.5,
          fontStyle: isItalic ? FontStyle.italic : FontStyle.normal,
          color: DesktopTheme.textPrimary,
        ),
      ));
    }

    return Text.rich(
      TextSpan(children: spans),
    );
  }

  TodoBlockData? _buildSessionTodoBlockFromTimeline() {
    final steps = widget.controller.runTimelineSteps;
    if (steps.isEmpty) return null;

    final items = <TodoTaskItem>[];
    int doneCount = 0;
    String? runningTitle;

    for (final s in steps) {
      final title = s['title']?.toString() ?? s['step']?.toString() ?? s['name']?.toString() ?? 'Шаг';
      final statusStr = s['status']?.toString() ?? 'pending';
      final TodoTaskStatus status;
      if (statusStr == 'done' || statusStr == 'completed') {
        status = TodoTaskStatus.completed;
        doneCount++;
      } else if (statusStr == 'running') {
        status = TodoTaskStatus.running;
        runningTitle = title;
      } else {
        status = TodoTaskStatus.pending;
      }
      items.add(TodoTaskItem(title: title, status: status));
    }

    final activeTitle = runningTitle ?? (items.isNotEmpty ? items.first.title : 'Задачи сессии');
    return TodoBlockData(
      title: activeTitle,
      completedCount: doneCount,
      totalCount: items.length,
      items: items,
      isExpanded: true,
    );
  }

  String _stripTodoLinesFromText(String raw) {
    final lines = raw.split('\n');
    final out = <String>[];
    bool inTodo = false;
    final todoHeaderRegex = RegExp(r'^(?:[^\w\s]*\s*)?(?:Todo|TODO|Задачи|План)[:\s]+(.*?)(?:\s+(\d+)\/(\d+))?$', caseSensitive: false);
    final taskItemRegex = RegExp(r'^\s*(?:[-*]\s*)?(?:\[([ xX>/-])\]|->|\([vV ]\)|•)\s*(.*)$');

    for (final line in lines) {
      final trimmed = line.trim();
      if (todoHeaderRegex.hasMatch(trimmed)) {
        inTodo = true;
        continue;
      }
      if (inTodo) {
        if (taskItemRegex.hasMatch(trimmed) || trimmed.isEmpty) {
          continue;
        } else {
          inTodo = false;
        }
      }
      out.add(line);
    }
    return out.join('\n').trim();
  }

  Widget _buildMessageContent(BuildContext context, ChatMessage msg) {
    final isLastBotMessage = widget.controller.messages.isNotEmpty &&
        widget.controller.messages.last == msg &&
        msg.chatMessageType == ChatMessageType.bot;

    final showTodo = msg.metadata?['show_todo_widget'] == true ||
        widget.controller.showTodoWidget.value ||
        widget.controller.currentSessionMode.value == 'task' ||
        widget.controller.currentSessionMode.value == 'ralph' ||
        widget.controller.currentSessionMode.value == 'admin';

    final todosInMsg = showTodo
        ? (msg.todoBlocks.isNotEmpty
            ? msg.todoBlocks
            : DesktopTaskWorkspaceController.parseTodoBlocksFromText(msg.text))
        : <TodoBlockData>[];

    TodoBlockData? sessionTodoBlock;
    if (showTodo && todosInMsg.isEmpty && isLastBotMessage && widget.controller.runTimelineSteps.isNotEmpty) {
      sessionTodoBlock = _buildSessionTodoBlockFromTimeline();
    }

    String contentText = msg.text;
    if (showTodo && todosInMsg.isNotEmpty) {
      contentText = _stripTodoLinesFromText(msg.text);
    }

    return SelectionArea(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (todosInMsg.isNotEmpty)
            for (final tb in todosInMsg)
              StatefulBuilder(
                builder: (ctx, setTodoState) {
                  return _buildTodoBlockWidget(
                    context,
                    tb,
                    onToggle: () => setTodoState(() => tb.isExpanded = !tb.isExpanded),
                  );
                },
              )
          else if (sessionTodoBlock != null) ...[
            Builder(
              builder: (ctx) {
                final sBlock = sessionTodoBlock!;
                return StatefulBuilder(
                  builder: (ctx, setTodoState) {
                    return _buildTodoBlockWidget(
                      context,
                      sBlock,
                      onToggle: () => setTodoState(() => sBlock.isExpanded = !sBlock.isExpanded),
                    );
                  },
                );
              },
            ),
          ],
          ..._parseAndBuildMessageBody(context, msg, contentText),
        ],
      ),
    );
  }

  List<Widget> _parseAndBuildMessageBody(BuildContext context, ChatMessage msg, String text) {
    final widgets = <Widget>[];

    final invokeRegex = RegExp(r'<invoke\s+name="([^"]+)">([\s\S]*?)(?:<\/invoke>|$)', caseSensitive: false);
    final paramRegex = RegExp(r'<parameter\s+name="([^"]+)">([\s\S]*?)<\/parameter>', caseSensitive: false);

    int lastPos = 0;
    final invokeMatches = invokeRegex.allMatches(text).toList();

    if (invokeMatches.isEmpty) {
      return [_buildMarkdownOrCodeBlocks(context, msg, text)];
    }

    final pendingInvokeSteps = <AgentActionStep>[];

    void flushPendingInvokes() {
      if (pendingInvokeSteps.isNotEmpty) {
        final list = List<AgentActionStep>.from(pendingInvokeSteps);
        pendingInvokeSteps.clear();
        widgets.add(StatefulBuilder(
          builder: (ctx, setStepState) {
            return Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: list.map((s) {
                return Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    _buildSingleActionRow(s, isParentStreaming: msg.isStreaming, onToggle: () => setStepState(() => s.isExpanded = !s.isExpanded)),
                    if (s.isExpanded && s.details != null && s.details!.isNotEmpty)
                      _buildActionStepDetails(s.details!),
                  ],
                );
              }).toList(),
            );
          },
        ));
      }
    }

    for (final m in invokeMatches) {
      if (m.start > lastPos) {
        final textBefore = text.substring(lastPos, m.start).trim();
        if (textBefore.isNotEmpty) {
          flushPendingInvokes();
          widgets.add(_buildMarkdownOrCodeBlocks(context, msg, textBefore));
        }
      }

      final toolName = m.group(1) ?? 'terminal';
      final body = m.group(2) ?? '';
      final params = <String, String>{};
      for (final p in paramRegex.allMatches(body)) {
        final pName = p.group(1) ?? '';
        final pVal = p.group(2) ?? '';
        params[pName] = pVal;
      }

      final lower = toolName.toLowerCase();
      final AgentActionType actionType;
      String actionTitle;
      if (lower.contains('terminal') || lower.contains('bash') || lower.contains('command') || lower.contains('cmd')) {
        actionType = AgentActionType.runningTerminal;
        actionTitle = params['command'] ?? params['CommandLine'] ?? body.trim();
      } else if (lower.contains('search') || lower.contains('grep') || lower.contains('find') || lower.contains('explore')) {
        actionType = AgentActionType.searchingFiles;
        actionTitle = params['query'] ?? params['Query'] ?? body.trim();
      } else if (lower.contains('read') || lower.contains('view') || lower.contains('cat')) {
        actionType = AgentActionType.readingFile;
        actionTitle = params['path'] ?? params['AbsolutePath'] ?? body.trim();
      } else if (lower.contains('write') || lower.contains('edit') || lower.contains('replace')) {
        actionType = AgentActionType.editingFile;
        actionTitle = params['path'] ?? params['TargetFile'] ?? body.trim();
      } else {
        actionType = AgentActionType.analyzingCode;
        actionTitle = params.isNotEmpty ? params.values.first : body.trim();
      }

      pendingInvokeSteps.add(AgentActionStep(
        title: actionTitle.replaceAll('&amp;&amp;', '&&').replaceAll('&gt;', '>').replaceAll('&lt;', '<'),
        type: actionType,
        details: params.isNotEmpty ? params.entries.map((e) => '${e.key}: ${e.value}').join('\n') : body.trim(),
        isRunning: false,
      ));

      lastPos = m.end;
    }

    flushPendingInvokes();

    if (lastPos < text.length) {
      final textAfter = text.substring(lastPos).trim();
      if (textAfter.isNotEmpty) {
        widgets.add(_buildMarkdownOrCodeBlocks(context, msg, textAfter));
      }
    }

    return widgets;
  }

  Widget _buildMarkdownOrCodeBlocks(BuildContext context, ChatMessage msg, String rawText) {
    // 1. Check for XML style <question>...</question>
    final xmlMatch = RegExp(r'<question>([\s\S]*?)<\/question>').firstMatch(rawText);
    if (xmlMatch != null) {
      final qData = InteractiveQuestionData.tryParse(xmlMatch.group(1)!);
      if (qData != null) {
        final prefix = rawText.substring(0, xmlMatch.start).trim();
        final suffix = rawText.substring(xmlMatch.end).trim();
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (prefix.isNotEmpty) _buildFormattedMarkdown(context, prefix),
            InteractiveQuestionCard(
              data: qData,
              initialAnswer: msg.selectedQuestionAnswer,
              onAnswer: (ans) => widget.controller.submitQuestionAnswer(msg, ans),
            ),
            if (suffix.isNotEmpty) _buildFormattedMarkdown(context, suffix),
          ],
        );
      }
    }

    if (!rawText.contains('```')) {
      return _buildFormattedMarkdown(context, rawText);
    }

    final parts = rawText.split('```');
    final widgets = <Widget>[];

    for (int i = 0; i < parts.length; i++) {
      final part = parts[i];
      if (i % 2 == 0) {
        if (part.trim().isNotEmpty) {
          widgets.add(_buildFormattedMarkdown(context, part.trim()));
        }
      } else {
        final lines = part.split('\n');
        final firstLine = lines.isNotEmpty ? lines.first.trim() : '';
        String? filePath;
        String lang = 'text';

        // Check if this block is an interactive question
        if (firstLine.toLowerCase().startsWith('question')) {
          final codeBody = lines.length > 1 ? lines.sublist(1).join('\n').trim() : '';
          final qData = InteractiveQuestionData.tryParse(codeBody);
          if (qData != null) {
            widgets.add(InteractiveQuestionCard(
              data: qData,
              initialAnswer: msg.selectedQuestionAnswer,
              onAnswer: (ans) => widget.controller.submitQuestionAnswer(msg, ans),
            ));
            continue;
          }
        }

        if (firstLine.contains('title="')) {
          final match = RegExp(r'title="([^"]+)"').firstMatch(firstLine);
          filePath = match?.group(1);
          lang = firstLine.split(' ').first;
        } else if (firstLine.contains(':')) {
          final p = firstLine.split(':');
          lang = p[0].trim();
          filePath = p.sublist(1).join(':').trim();
        } else {
          lang = firstLine.isNotEmpty ? firstLine : 'text';
          if (lines.length > 1) {
            final secondLine = lines[1].trim();
            if (secondLine.startsWith('// file:') || secondLine.startsWith('// path:') || secondLine.startsWith('# file:')) {
              filePath = secondLine.split(':').last.trim();
            } else if (secondLine.startsWith('// ') && secondLine.contains('.')) {
              final candidate = secondLine.substring(3).trim();
              if (!candidate.contains(' ') && candidate.length < 60) {
                filePath = candidate;
              }
            }
          }
        }

        final codeBody = lines.length > 1 ? lines.sublist(1).join('\n').trim() : part.trim();
        widgets.add(_buildArtifactCard(context, lang: lang, filePath: filePath, codeBody: codeBody));
      }
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: widgets,
    );
  }

  String _formatMessageTimestamp(DateTime? dt) {
    final target = dt ?? DateTime.now();
    final hour = target.hour > 12 ? target.hour - 12 : (target.hour == 0 ? 12 : target.hour);
    final period = target.hour >= 12 ? 'PM' : 'AM';
    final minute = target.minute.toString().padLeft(2, '0');
    return '${target.month}/${target.day}, $hour:$minute $period';
  }

  Widget _buildMessageReactionsRow(BuildContext context, ChatMessage msg) {
    bool isLiked = false;
    bool isDisliked = false;

    return StatefulBuilder(
      builder: (context, setReactionState) {

        return Padding(
          padding: const EdgeInsets.only(top: 8),
          child: Row(
            children: [
              InkWell(
                onTap: () {
                  Clipboard.setData(ClipboardData(text: msg.text));
                  ScaffoldMessenger.of(context).showSnackBar(
                    SnackBar(
                      content: Text(DesktopI18n.copiedToClipboard),
                      duration: const Duration(seconds: 1),
                      behavior: SnackBarBehavior.floating,
                    ),
                  );
                },
                borderRadius: BorderRadius.circular(4),
                child: const Padding(
                  padding: EdgeInsets.all(4),
                  child: Icon(Icons.copy, size: 14, color: Color(0xFF94A3B8)),
                ),
              ),
              const SizedBox(width: 4),

              InkWell(
                onTap: () {
                  setReactionState(() {
                    isLiked = !isLiked;
                    if (isLiked) isDisliked = false;
                  });
                },
                borderRadius: BorderRadius.circular(4),
                child: Padding(
                  padding: const EdgeInsets.all(4),
                  child: Icon(
                    isLiked ? Icons.thumb_up : Icons.thumb_up_alt_outlined,
                    size: 14,
                    color: isLiked ? DesktopTheme.accentBrand : const Color(0xFF94A3B8),
                  ),
                ),
              ),
              const SizedBox(width: 4),

              InkWell(
                onTap: () {
                  setReactionState(() {
                    isDisliked = !isDisliked;
                    if (isDisliked) isLiked = false;
                  });
                },
                borderRadius: BorderRadius.circular(4),
                child: Padding(
                  padding: const EdgeInsets.all(4),
                  child: Icon(
                    isDisliked ? Icons.thumb_down : Icons.thumb_down_alt_outlined,
                    size: 14,
                    color: isDisliked ? const Color(0xFFEF4444) : const Color(0xFF94A3B8),
                  ),
                ),
              ),
              const SizedBox(width: 4),

              InkWell(
                onTap: () {
                  widget.onBranchSideChat?.call(msg.text);
                },
                borderRadius: BorderRadius.circular(4),
                child: const Tooltip(
                  message: 'Открыть боковой диалог (Side Chat)',
                  child: Padding(
                    padding: EdgeInsets.all(4),
                    child: Icon(FontAwesomeIcons.codeBranch, size: 11, color: Color(0xFF94A3B8)),
                  ),
                ),
              ),
              const SizedBox(width: 8),

              if (msg.checkpointHash != null || (msg.filesChangedCount != null && msg.filesChangedCount! > 0)) ...[
                const SizedBox(width: 8),
                Tooltip(
                  message: DesktopI18n.tr('Откатить проект к этой контрольной точке (Rewind)', 'Revert project to this checkpoint (Rewind)'),
                  child: InkWell(
                    onTap: () => _confirmRevertToCheckpoint(context, msg),
                    borderRadius: BorderRadius.circular(4),
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                      decoration: BoxDecoration(
                        color: const Color(0xFFF59E0B).withOpacity(0.12),
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(color: const Color(0xFFF59E0B).withOpacity(0.3), width: 0.8),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          const Icon(Icons.history, size: 12, color: Color(0xFFF59E0B)),
                          const SizedBox(width: 3),
                          Text(
                            DesktopI18n.tr('Откатить', 'Revert'),
                            style: const TextStyle(fontSize: 10, color: Color(0xFFF59E0B), fontWeight: FontWeight.bold),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
              ],

              Text(
                _formatMessageTimestamp(msg.createdAt),
                style: const TextStyle(fontSize: 11, color: Color(0xFF64748B), fontFamily: 'Consolas'),
              ),
            ],
          ),
        );
      },
    );
  }

  /// Follow-up Action Chips (Point 4: 1-click suggestions)
  Widget _buildFollowUpActionChips(BuildContext context, ChatMessage msg) {
    if (msg.suggestedActions.isEmpty) return const SizedBox.shrink();

    return Padding(
      padding: const EdgeInsets.only(top: 8),
      child: Wrap(
        spacing: 6,
        runSpacing: 6,
        children: msg.suggestedActions.map((action) {
          return InkWell(
            onTap: () => widget.controller.executeFollowUpAction(action),
            borderRadius: BorderRadius.circular(6),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 5),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.35), width: 0.8),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const Icon(Icons.bolt, size: 12, color: DesktopTheme.accentBrand),
                  const SizedBox(width: 5),
                  Text(
                    action,
                    style: TextStyle(fontSize: 11, fontWeight: FontWeight.w500, color: DesktopTheme.textPrimary),
                  ),
                ],
              ),
            ),
          );
        }).toList(),
      ),
    );
  }

  /// Confirmation dialog before rolling back project files to checkpoint
  void _confirmRevertToCheckpoint(BuildContext context, ChatMessage msg) {
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: DesktopTheme.bgSurface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(12),
          side: BorderSide(color: DesktopTheme.borderSubtle),
        ),
        title: Row(
          children: [
            const Icon(Icons.history, size: 20, color: Color(0xFFF59E0B)),
            const SizedBox(width: 8),
            Text(DesktopI18n.tr('Откатить проект?', 'Revert project?'), style: const TextStyle(fontSize: 14, fontWeight: FontWeight.bold)),
          ],
        ),
        content: Text(
          DesktopI18n.tr(
            'Вы действительно хотите откатить файлы проекта к состоянию до выполнения этого шага? Текущие несохраненные изменения в рабочей директории будут сброшены.',
            'Are you sure you want to revert project files to the state prior to this step? Unsaved local changes will be reset.',
          ),
          style: const TextStyle(fontSize: 12),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text(DesktopI18n.tr('Отмена', 'Cancel'), style: TextStyle(color: DesktopTheme.textMuted)),
          ),
          ElevatedButton(
            onPressed: () {
              Navigator.of(ctx).pop();
              widget.controller.revertToCheckpoint(msg);
            },
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFFF59E0B),
              foregroundColor: const Color(0xFF0F172A),
            ),
            child: Text(DesktopI18n.tr('Откатить', 'Revert'), style: const TextStyle(fontWeight: FontWeight.bold)),
          ),
        ],
      ),
    );
  }

  /// Confirmation dialog before rolling back conversation and files to this user message
  void _confirmRollbackToUserMessage(BuildContext context, ChatMessage msg) {
    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: DesktopTheme.bgSurface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(12),
          side: BorderSide(color: DesktopTheme.borderSubtle),
        ),
        title: Row(
          children: [
            const Icon(Icons.history, size: 20, color: Color(0xFFF59E0B)),
            const SizedBox(width: 8),
            Text(DesktopI18n.tr('Откат к сообщению', 'Rollback to message'), style: const TextStyle(fontSize: 14, fontWeight: FontWeight.bold)),
          ],
        ),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(
              DesktopI18n.tr(
                'Вы собираетесь откатить диалог и файлы проекта до состояния этого сообщения.\nВсе последующие ответы агента и несохраненные правки в коде будут отменены.',
                'You are about to roll back the conversation and project files to this message.\nSubsequent agent responses and unsaved code edits will be discarded.',
              ),
              style: const TextStyle(fontSize: 12, height: 1.4),
            ),
            const SizedBox(height: 12),
            Container(
              width: double.infinity,
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: DesktopTheme.borderSubtle),
              ),
              child: Text(
                msg.text.length > 140 ? '${msg.text.substring(0, 140)}...' : msg.text,
                style: TextStyle(fontSize: 11.5, fontFamily: 'Consolas', color: DesktopTheme.textMuted),
                maxLines: 3,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text(DesktopI18n.tr('Отмена', 'Cancel'), style: TextStyle(color: DesktopTheme.textMuted)),
          ),
          OutlinedButton(
            onPressed: () {
              Navigator.of(ctx).pop();
              widget.controller.rollbackToMessage(msg, putTextInInput: false);
            },
            style: OutlinedButton.styleFrom(
              foregroundColor: DesktopTheme.textPrimary,
              side: BorderSide(color: DesktopTheme.borderSubtle),
            ),
            child: Text(DesktopI18n.tr('Откатить и оставить', 'Rollback & keep')),
          ),
          ElevatedButton(
            onPressed: () {
              Navigator.of(ctx).pop();
              widget.controller.rollbackToMessage(msg, putTextInInput: true);
            },
            style: ElevatedButton.styleFrom(
              backgroundColor: const Color(0xFFF59E0B),
              foregroundColor: const Color(0xFF0F172A),
            ),
            child: Text(DesktopI18n.tr('Откатить и редактировать', 'Rollback & edit'), style: const TextStyle(fontWeight: FontWeight.bold)),
          ),
        ],
      ),
    );
  }

  /// System file icon button for project rules (AGENTS.md)
  Widget _buildProjectRulesIconButton() {
    return Tooltip(
      message: DesktopI18n.tr('Правила агентов (AGENTS.md)', 'Agent rules (AGENTS.md)'),
      child: InkWell(
        onTap: () => _showProjectRulesDialog(context),
        borderRadius: BorderRadius.circular(6),
        child: Container(
          width: 26,
          height: 26,
          alignment: Alignment.center,
          decoration: BoxDecoration(
            color: DesktopTheme.bgSurfaceElevated.withOpacity(0.6),
            borderRadius: BorderRadius.circular(6),
            border: Border.all(color: DesktopTheme.borderSubtle, width: 0.8),
          ),
          child: const Icon(
            Icons.description_outlined,
            size: 14,
            color: DesktopTheme.accentBrand,
          ),
        ),
      ),
    );
  }

  /// Circular Progress Indicator for context cache with hover tooltip
  Widget _buildCircularContextIndicator() {
    return Obx(() {
      final used = widget.controller.usedTokens.value;
      final max = widget.controller.maxTokens.value;
      final cost = widget.controller.estimatedCost.value;
      final ratio = max > 0 ? (used / max).clamp(0.0, 1.0) : 0.0;
      final pct = (ratio * 100).round();
      final isHigh = ratio > 0.75;
      final isMedium = ratio > 0.5;

      Color badgeColor = const Color(0xFF10B981);
      if (isHigh) {
        badgeColor = const Color(0xFFEF4444);
      } else if (isMedium) {
        badgeColor = const Color(0xFFF59E0B);
      }

      final tooltipMsg = 'Контекст: ${(used / 1000).toStringAsFixed(1)}k / ${(max / 1000).toStringAsFixed(0)}k ($pct%)\n'
          'Токенов: $used / $max\n'
          'Ориентировочная стоимость: \$${cost.toStringAsFixed(4)}'
          '${isHigh || widget.controller.messages.length > 4 ? "\nНажмите для сжатия контекста" : ""}';

      return Tooltip(
        message: tooltipMsg,
        child: InkWell(
          onTap: () {
            if (isHigh || widget.controller.messages.length > 4) {
              widget.controller.compactContext();
            }
          },
          borderRadius: BorderRadius.circular(6),
          child: Container(
            width: 26,
            height: 26,
            alignment: Alignment.center,
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated.withOpacity(0.6),
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: DesktopTheme.borderSubtle, width: 0.8),
            ),
            child: SizedBox(
              width: 14,
              height: 14,
              child: CircularProgressIndicator(
                value: ratio == 0 ? 0.04 : ratio,
                strokeWidth: 2.2,
                backgroundColor: DesktopTheme.borderSubtle,
                color: badgeColor,
              ),
            ),
          ),
        ),
      );
    });
  }

  /// Dialog to view and edit AGENTS.md project rules
  void _showProjectRulesDialog(BuildContext context) {
    widget.controller.loadProjectRules();
    final editController = TextEditingController(text: widget.controller.projectRulesContent.value);

    showDialog(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: DesktopTheme.bgSurface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(12),
          side: BorderSide(color: DesktopTheme.borderSubtle),
        ),
        title: Row(
          children: [
            const Icon(Icons.rule_folder_outlined, size: 18, color: DesktopTheme.accentBrand),
            const SizedBox(width: 8),
            Text(
              DesktopI18n.tr('Правила проекта (AGENTS.md)', 'Project rules (AGENTS.md)'),
              style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
            ),
          ],
        ),
        content: SizedBox(
          width: 580,
          height: 380,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(
                DesktopI18n.tr(
                  'Инструкции и правила кодирования, передаваемые агенту в системном контексте:',
                  'System context instructions and coding rules passed to the agent:',
                ),
                style: TextStyle(fontSize: 11.5, color: DesktopTheme.textMuted),
              ),
              const SizedBox(height: 10),
              Expanded(
                child: Container(
                  padding: const EdgeInsets.all(10),
                  decoration: BoxDecoration(
                    color: DesktopTheme.isDark ? const Color(0xFF090D14) : const Color(0xFFF1F5F9),
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: TextField(
                    controller: editController,
                    maxLines: null,
                    expands: true,
                    style: TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                    decoration: const InputDecoration(
                      border: InputBorder.none,
                      isDense: true,
                      contentPadding: EdgeInsets.zero,
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text(DesktopI18n.tr('Отмена', 'Cancel'), style: TextStyle(color: DesktopTheme.textMuted)),
          ),
          ElevatedButton(
            onPressed: () {
              widget.controller.saveProjectRules(editController.text);
              Navigator.of(ctx).pop();
            },
            style: ElevatedButton.styleFrom(
              backgroundColor: DesktopTheme.accentBrand,
              foregroundColor: const Color(0xFF090D14),
            ),
            child: Text(DesktopI18n.tr('Сохранить', 'Save'), style: const TextStyle(fontWeight: FontWeight.bold)),
          ),
        ],
      ),
    );
  }

  /// Quick interactive terminal stdin chip button
  Widget _buildTerminalQuickStdinChip(String label, VoidCallback onTap, {bool isDanger = false}) {
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(4),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 2),
        decoration: BoxDecoration(
          color: isDanger ? const Color(0xFFEF4444).withOpacity(0.15) : DesktopTheme.accentBrand.withOpacity(0.12),
          borderRadius: BorderRadius.circular(4),
          border: Border.all(
            color: isDanger ? const Color(0xFFEF4444).withOpacity(0.4) : DesktopTheme.accentBrand.withOpacity(0.3),
            width: 0.8,
          ),
        ),
        child: Text(
          label,
          style: TextStyle(
            fontSize: 10,
            fontFamily: 'Consolas',
            fontWeight: FontWeight.bold,
            color: isDanger ? const Color(0xFFEF4444) : DesktopTheme.accentBrand,
          ),
        ),
      ),
    );
  }

  // ==========================================
  // POPUP MENUS
  // ==========================================
  // Helper to show Cyber-minimal anchored menu adhering to DESIGN_SYSTEM.md §4.2:
  // Computes exact menu height from items (including 16px vertical menu padding) so the menu
  // sits strictly 6px above bottom-bar triggers or 4px below upper-area triggers with no gap or overlap.
  Future<T?> _showAnchoredCyberMenu<T>({
    required BuildContext buttonContext,
    required List<PopupMenuEntry<T>> items,
    double minWidth = 220,
  }) async {
    final RenderBox? button = buttonContext.findRenderObject() as RenderBox?;
    final RenderBox? overlay = Overlay.of(buttonContext).context.findRenderObject() as RenderBox?;
    if (button == null || overlay == null) return null;

    final buttonTopLeft = button.localToGlobal(Offset.zero, ancestor: overlay);
    final buttonBottomRight = button.localToGlobal(button.size.bottomRight(Offset.zero), ancestor: overlay);
    final screenHeight = overlay.size.height;
    final screenWidth = overlay.size.width;

    // Exact rendered menu height: Flutter PopupMenu adds 8px vertical padding top and bottom.
    final double exactHeight = items.fold<double>(
      16.0,
      (sum, entry) => sum + entry.height,
    );
    final double menuHeight = exactHeight.clamp(48.0, screenHeight - 24.0);

    // Trigger in lower half / near bottom opens UPWARDS (DESIGN_SYSTEM.md §4.2)
    final isBottomHalf = buttonBottomRight.dy > screenHeight / 2;

    final double top;
    final double bottom;
    if (isBottomHalf) {
      // Pop UPWARDS: menu bottom ends strictly 6px above button top.
      top = (buttonTopLeft.dy - menuHeight - 6.0).clamp(8.0, screenHeight - menuHeight - 8.0);
      bottom = (screenHeight - (top + menuHeight)).clamp(8.0, screenHeight - top);
    } else {
      // Pop DOWNWARDS: menu top starts strictly 4px below button bottom.
      top = (buttonBottomRight.dy + 4.0).clamp(8.0, screenHeight - menuHeight - 8.0);
      bottom = (screenHeight - (top + menuHeight)).clamp(8.0, screenHeight - top);
    }

    // Horizontal anchoring: let Flutter align left edge when button is in left half,
    // or right edge flush with buttonBottomRight.dx when in right half.
    final double left = buttonTopLeft.dx.clamp(8.0, screenWidth - 8.0);
    final double right = (screenWidth - buttonBottomRight.dx).clamp(8.0, screenWidth - 8.0);

    return showMenu<T>(
      context: buttonContext,
      position: RelativeRect.fromLTRB(left, top, right, bottom),
      constraints: BoxConstraints(
        minWidth: minWidth,
        maxWidth: minWidth > 320 ? minWidth : 340,
      ),
      items: items,
      color: DesktopTheme.bgSurface,
      surfaceTintColor: Colors.transparent,
      shape: RoundedRectangleBorder(
        borderRadius: BorderRadius.circular(8),
        side: BorderSide(color: DesktopTheme.borderSubtle, width: 1),
      ),
      elevation: 8,
    );
  }

  /// Thumbnails of the image attachments waiting to be sent, above the chips.
  Widget _buildImageAttachmentPreviews() {
    return Obx(() {
      final images = widget.controller.attachments
          .where((a) => imageAttachmentPath(a) != null)
          .toList(growable: false);
      if (images.isEmpty) return const SizedBox.shrink();
      return Padding(
        padding: const EdgeInsets.only(left: 14, top: 10, right: 14),
        child: Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [for (final att in images) _buildImageThumbnail(att)],
        ),
      );
    });
  }

  /// A single image thumbnail with a remove affordance.
  Widget _buildImageThumbnail(String attachment) {
    final raw = imageAttachmentPath(attachment) ?? '';
    final projectRoot = widget.controller.activeProjectPath.value ?? '';
    final abs = raw.isEmpty
        ? ''
        : (p.isAbsolute(raw) ? raw : p.join(projectRoot, raw));
    return Stack(
      children: [
        Container(
          width: 72,
          height: 72,
          clipBehavior: Clip.antiAlias,
          decoration: BoxDecoration(
            color: DesktopTheme.bgSurfaceElevated,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.4)),
          ),
          child: abs.isEmpty
              ? Icon(Icons.image_outlined, size: 20, color: DesktopTheme.textMuted)
              : Image.file(
                  File(abs),
                  fit: BoxFit.cover,
                  errorBuilder: (_, __, ___) =>
                      Icon(Icons.broken_image_outlined, size: 20, color: DesktopTheme.textMuted),
                ),
        ),
        Positioned(
          top: 2,
          right: 2,
          child: InkWell(
            onTap: () {
              final idx = widget.controller.attachments.indexOf(attachment);
              if (idx >= 0) widget.controller.removeAttachment(idx);
            },
            child: Container(
              padding: const EdgeInsets.all(2),
              decoration: BoxDecoration(
                color: Colors.black.withOpacity(0.55),
                shape: BoxShape.circle,
              ),
              child: const Icon(Icons.close, size: 11, color: Colors.white),
            ),
          ),
        ),
      ],
    );
  }

  /// Suggestion menu that opens while the user types a slash command.
  Widget _buildSlashCommandMenu() {
    return ValueListenableBuilder<TextEditingValue>(
      valueListenable: widget.controller.inputController,
      builder: (context, value, _) {
        final query = slashCommandQuery(value.text);
        if (query == null) return const SizedBox.shrink();
        final matches = matchSlashCommands(query);
        if (matches.isEmpty) return const SizedBox.shrink();
        return Padding(
          padding: const EdgeInsets.only(left: 14, top: 8, right: 14),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              for (final cmd in matches)
                InkWell(
                  onTap: () => widget.controller.applySlashCommand(cmd),
                  borderRadius: BorderRadius.circular(6),
                  child: Container(
                    margin: const EdgeInsets.only(bottom: 4),
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
                    decoration: BoxDecoration(
                      color: DesktopTheme.bgSurfaceElevated,
                      borderRadius: BorderRadius.circular(6),
                      border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.35)),
                    ),
                    child: Row(
                      children: [
                        Text(
                          cmd.usage,
                          style: const TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.accentBrand),
                        ),
                        const SizedBox(width: 10),
                        Expanded(
                          child: Text(
                            DesktopI18n.tr(cmd.ruDescription, cmd.enDescription),
                            style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
            ],
          ),
        );
      },
    );
  }

  Widget _buildAddMenuButton() {
    return Builder(
      builder: (btnCtx) => Tooltip(
        message: DesktopI18n.addContextTooltip,
        child: InkWell(
          key: OmnesTestKeys.composerAddBtn,
          onTap: () async {
            final val = await _showAnchoredCyberMenu<String>(
              buttonContext: btnCtx,
              minWidth: 260,
              items: [
                _buildPopupItem('attachment', Icons.attach_file, DesktopI18n.tr('Прикрепить файл / изображение...', 'Attach file / image...')),
                _buildPopupItem('paste_image', Icons.content_paste_go, DesktopI18n.tr('Вставить скриншот из буфера (Ctrl+V)', 'Paste screenshot from clipboard (Ctrl+V)')),
                _buildPopupItem('mention', Icons.alternate_email, DesktopI18n.mentionFileItem),
                _buildPopupItem('command', Icons.terminal, DesktopI18n.insertCommandItem),
              ],
            );
            if (val == 'attachment') {
              widget.controller.pickFilesFromDisk();
            } else if (val == 'paste_image') {
              widget.controller.pasteScreenshotFromClipboard().then((hasImage) {
                if (!hasImage) {
                  Get.snackbar(
                    DesktopI18n.tr('Скриншот', 'Screenshot'),
                    DesktopI18n.tr(
                      'В буфере обмена нет изображения. Сделайте снимок (Win+Shift+S) и повторите.',
                      'No image in clipboard. Capture a screenshot (Win+Shift+S) and try again.',
                    ),
                    snackPosition: SnackPosition.BOTTOM,
                    duration: const Duration(seconds: 2),
                  );
                }
              });
            } else if (val == 'mention') {
              widget.controller.addAttachment('@lib/main.dart');
            } else if (val == 'command') {
              widget.controller.inputController.text = '/goal ';
            }
          },
          borderRadius: BorderRadius.circular(6),
          child: Container(
            width: 28,
            height: 28,
            decoration: BoxDecoration(
              color: DesktopTheme.isDark ? const Color(0xFF282D37) : const Color(0xFF334155),
              borderRadius: BorderRadius.circular(6),
            ),
            child: const Icon(Icons.add, size: 16, color: Colors.white),
          ),
        ),
      ),
    );
  }

  Widget _buildPermissionModeMenuButton() {
    return Obx(() {
      final mode = widget.controller.permissionMode.value;

      return Builder(
        builder: (btnCtx) => Tooltip(
          message: DesktopI18n.permissionModeTooltip,
          child: InkWell(
            key: OmnesTestKeys.composerPermissionBtn,
            onTap: () async {
              final selected = await _showAnchoredCyberMenu<PermissionMode>(
                buttonContext: btnCtx,
                minWidth: 280,
                items: [
                  _buildPermissionItem(
                    PermissionMode.askBeforeChanges,
                    Icons.pan_tool_outlined,
                    DesktopI18n.askBeforeChangesTitle,
                    DesktopI18n.askBeforeChangesDesc,
                    mode == PermissionMode.askBeforeChanges,
                  ),
                  _buildPermissionItem(
                    PermissionMode.editAutomatically,
                    Icons.shield_outlined,
                    DesktopI18n.editAutomaticallyTitle,
                    DesktopI18n.editAutomaticallyDesc,
                    mode == PermissionMode.editAutomatically,
                  ),
                  _buildPermissionItem(
                    PermissionMode.planMode,
                    Icons.calendar_today_outlined,
                    DesktopI18n.planModeTitle,
                    DesktopI18n.planModeDesc,
                    mode == PermissionMode.planMode,
                  ),
                  _buildPermissionItem(
                    PermissionMode.fullAccess,
                    Icons.security,
                    DesktopI18n.fullAccessTitle,
                    DesktopI18n.fullAccessDesc,
                    mode == PermissionMode.fullAccess,
                  ),
                ],
              );
              if (selected != null) {
                widget.controller.setPermissionMode(selected);
              }
            },
            borderRadius: BorderRadius.circular(6),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              decoration: BoxDecoration(
                color: DesktopTheme.isDark ? const Color(0xFF282D37) : const Color(0xFF334155),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Icon(
                    mode == PermissionMode.fullAccess ? Icons.security : Icons.pan_tool_outlined,
                    size: 13,
                    color: mode == PermissionMode.fullAccess ? const Color(0xFFF59E0B) : const Color(0xFFCBD5E1),
                  ),
                  const SizedBox(width: 6),
                  Text(
                    mode.label,
                    style: TextStyle(
                      fontSize: 12,
                      color: mode == PermissionMode.fullAccess ? const Color(0xFFF59E0B) : Colors.white,
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(width: 4),
                  const Icon(Icons.keyboard_arrow_down, size: 14, color: Color(0xFF94A3B8)),
                ],
              ),
            ),
          ),
        ),
      );
    });
  }

  Widget _buildProviderMenuButton() {
    return Obx(() {
      final activeProvId = widget.controller.activeProvider.value;
      final configuredProvs = widget.controller.configuredProviders;
      final hasProviders = configuredProvs.isNotEmpty;

      final currentProv = configuredProvs.firstWhereOrNull((p) => p['id'] == activeProvId);
      final displayName = currentProv?['name'] as String? ?? (hasProviders ? configuredProvs.first['name'] as String : DesktopI18n.tr('Нет провайдеров', 'No providers'));

      return Builder(
        builder: (btnCtx) => Tooltip(
          message: hasProviders ? DesktopI18n.tr('Выбор LLM-провайдера', 'Select LLM provider') : DesktopI18n.tr('Провайдеры не настроены (нажмите для настройки)', 'Providers not configured (click to configure)'),
          child: InkWell(
            key: OmnesTestKeys.composerProviderBtn,
            onTap: () async {
              final val = await _showAnchoredCyberMenu<String>(
                buttonContext: btnCtx,
                minWidth: 230,
                items: !hasProviders
                    ? [
                        PopupMenuItem(
                          enabled: false,
                          height: 28,
                          child: Text(
                            DesktopI18n.tr('НЕТ ПОДКЛЮЧЕННЫХ ПРОВАЙДЕРОВ', 'NO CONNECTED PROVIDERS'),
                            style: const TextStyle(fontSize: 10, color: Color(0xFFEF4444), fontWeight: FontWeight.bold),
                          ),
                        ),
                        PopupMenuItem(
                          value: 'manage',
                          height: 40,
                          child: Row(
                            children: [
                              const Icon(Icons.add_circle_outline, size: 14, color: DesktopTheme.accentBrand),
                              const SizedBox(width: 8),
                              Text(
                                DesktopI18n.tr('Подключить провайдер (API Key)...', 'Connect provider (API Key)...'),
                                style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary),
                              ),
                            ],
                          ),
                        ),
                      ]
                    : [
                        PopupMenuItem(
                          enabled: false,
                          height: 28,
                          child: Text(
                            DesktopI18n.tr('АКТИВНЫЕ ПРОВАЙДЕРЫ', 'ACTIVE PROVIDERS'),
                            style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted, fontWeight: FontWeight.bold),
                          ),
                        ),
                        for (final p in configuredProvs)
                          PopupMenuItem<String>(
                            value: p['id'] as String,
                            height: 34,
                            child: Row(
                              children: [
                                Icon(
                                  p['isCustom'] == true ? Icons.cloud_queue : Icons.hub_outlined,
                                  size: 13,
                                  color: activeProvId == p['id'] ? DesktopTheme.accentBrand : DesktopTheme.textMuted,
                                ),
                                const SizedBox(width: 8),
                                Expanded(
                                  child: Text(
                                    p['name'] as String,
                                    style: TextStyle(
                                      fontSize: 12,
                                      color: activeProvId == p['id'] ? DesktopTheme.accentBrand : DesktopTheme.textPrimary,
                                      fontWeight: activeProvId == p['id'] ? FontWeight.w600 : FontWeight.w500,
                                    ),
                                    overflow: TextOverflow.ellipsis,
                                  ),
                                ),
                                if (activeProvId == p['id'])
                                  const Icon(Icons.check, size: 14, color: DesktopTheme.accentBrand),
                              ],
                            ),
                          ),
                        const PopupMenuDivider(height: 8),
                        PopupMenuItem(
                          value: 'manage',
                          height: 36,
                          child: Row(
                            children: [
                              Icon(Icons.settings_outlined, size: 14, color: DesktopTheme.textMuted),
                              const SizedBox(width: 8),
                              Text(DesktopI18n.tr('Управление провайдерами...', 'Manage providers...'), style: TextStyle(fontSize: 12, color: DesktopTheme.textSecondary)),
                            ],
                          ),
                        ),
                      ],
              );
              if (val == 'manage') {
                widget.onOpenSettings?.call();
              } else if (val != null) {
                widget.controller.setProvider(val);
              }
            },
            borderRadius: BorderRadius.circular(6),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              decoration: BoxDecoration(
                color: DesktopTheme.isDark ? const Color(0xFF282D37) : const Color(0xFF334155),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Container(
                    width: 6,
                    height: 6,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: hasProviders ? const Color(0xFF10B981) : const Color(0xFFEF4444),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Icon(
                    currentProv?['isCustom'] == true ? Icons.cloud_queue : Icons.hub_outlined,
                    size: 11,
                    color: hasProviders ? DesktopTheme.accentBrand : const Color(0xFFFCA5A5),
                  ),
                  const SizedBox(width: 5),
                  Text(
                    displayName,
                    style: TextStyle(
                      fontSize: 12,
                      color: hasProviders ? Colors.white : const Color(0xFFFCA5A5),
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(width: 4),
                  const Icon(Icons.keyboard_arrow_down, size: 14, color: Color(0xFF94A3B8)),
                ],
              ),
            ),
          ),
        ),
      );
    });
  }

  Widget _buildModelMenuButton() {
    return Obx(() {
      final active = widget.controller.activeModel.value;
      final configured = widget.controller.configuredModels;
      final hasConfigured = configured.isNotEmpty;
      final hasActiveModel = hasConfigured && active != 'Провайдер не настроен' && active != 'Provider not configured';

      return Builder(
        builder: (btnCtx) => Tooltip(
          message: hasConfigured ? DesktopI18n.modelTooltip : DesktopI18n.tr('Нет доступных моделей', 'No available models'),
          child: InkWell(
            key: OmnesTestKeys.composerModelBtn,
            onTap: () async {
              final val = await _showAnchoredCyberMenu<String>(
                buttonContext: btnCtx,
                minWidth: 230,
                items: !hasConfigured
                    ? [
                        PopupMenuItem(
                          enabled: false,
                          height: 28,
                          child: Text(
                            DesktopI18n.tr('НЕТ ДОСТУПНЫХ МОДЕЛЕЙ', 'NO AVAILABLE MODELS'),
                            style: const TextStyle(fontSize: 10, color: Color(0xFFEF4444), fontWeight: FontWeight.bold),
                          ),
                        ),
                        PopupMenuItem(
                          value: 'manage',
                          height: 40,
                          child: Row(
                            children: [
                              const Icon(Icons.add_circle_outline, size: 14, color: DesktopTheme.accentBrand),
                              const SizedBox(width: 8),
                              Text(
                                DesktopI18n.tr('Подключить провайдер (API Key)...', 'Connect provider (API Key)...'),
                                style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary),
                              ),
                            ],
                          ),
                        ),
                      ]
                    : [
                        PopupMenuItem(
                          enabled: false,
                          height: 28,
                          child: Text(
                            DesktopI18n.tr('ДОСТУПНЫЕ МОДЕЛИ', 'AVAILABLE MODELS'),
                            style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted, fontWeight: FontWeight.bold),
                          ),
                        ),
                        for (final m in configured)
                          _buildModelItem(m, active == m),
                        const PopupMenuDivider(height: 8),
                        PopupMenuItem(
                          value: 'refresh',
                          height: 36,
                          child: Row(
                            children: [
                              const Icon(Icons.sync, size: 14, color: DesktopTheme.accentBrand),
                              const SizedBox(width: 8),
                              Text(DesktopI18n.tr('Загрузить модели с BASE_URL', 'Fetch models from BASE_URL'), style: const TextStyle(fontSize: 12, color: DesktopTheme.accentBrand)),
                            ],
                          ),
                        ),
                        PopupMenuItem(
                          value: 'manage',
                          height: 36,
                          child: Row(
                            children: [
                              Icon(Icons.settings_outlined, size: 14, color: DesktopTheme.textMuted),
                              const SizedBox(width: 8),
                              Text(DesktopI18n.providerSettingsAction, style: TextStyle(fontSize: 12, color: DesktopTheme.textSecondary)),
                            ],
                          ),
                        ),
                      ],
              );
              if (val == 'manage') {
                widget.onOpenSettings?.call();
              } else if (val == 'refresh') {
                widget.controller.fetchModelsForProvider(widget.controller.activeProvider.value, notify: true);
              } else if (val != null) {
                widget.controller.setModel(val);
              }
            },
            borderRadius: BorderRadius.circular(6),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              decoration: BoxDecoration(
                color: DesktopTheme.isDark ? const Color(0xFF282D37) : const Color(0xFF334155),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  Container(
                    width: 6,
                    height: 6,
                    decoration: BoxDecoration(
                      shape: BoxShape.circle,
                      color: hasActiveModel ? const Color(0xFF10B981) : const Color(0xFFEF4444),
                    ),
                  ),
                  const SizedBox(width: 6),
                  Text(
                    hasActiveModel ? active : DesktopI18n.tr('Модель не выбрана', 'No model selected'),
                    style: TextStyle(
                      fontSize: 12,
                      color: hasActiveModel ? Colors.white : const Color(0xFFFCA5A5),
                      fontWeight: FontWeight.w500,
                    ),
                  ),
                  const SizedBox(width: 4),
                  const Icon(Icons.keyboard_arrow_down, size: 14, color: Color(0xFF94A3B8)),
                ],
              ),
            ),
          ),
        ),
      );
    });
  }

  Widget _buildThoughtLevelMenuButton() {
    return Obx(() {
      final level = widget.controller.thoughtLevel.value;

      return Builder(
        builder: (btnCtx) => Tooltip(
          message: DesktopI18n.thoughtLevelTooltip,
          child: InkWell(
            key: OmnesTestKeys.composerThoughtBtn,
            onTap: () async {
              final selected = await _showAnchoredCyberMenu<String>(
                buttonContext: btnCtx,
                minWidth: 160,
                items: [
                  _buildThoughtItem('Low', level == 'Low'),
                  _buildThoughtItem('High', level == 'High'),
                  _buildThoughtItem('Max', level == 'Max'),
                ],
              );
              if (selected != null) {
                widget.controller.setThoughtLevel(selected);
              }
            },
            borderRadius: BorderRadius.circular(6),
            child: Container(
              padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
              decoration: BoxDecoration(
                color: DesktopTheme.isDark ? const Color(0xFF282D37) : const Color(0xFF334155),
                borderRadius: BorderRadius.circular(6),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const Icon(FontAwesomeIcons.brain, size: 12, color: DesktopTheme.accentBrand),
                  const SizedBox(width: 6),
                  Text(level, style: const TextStyle(fontSize: 12, color: Colors.white, fontWeight: FontWeight.w500)),
                  const SizedBox(width: 4),
                  const Icon(Icons.keyboard_arrow_down, size: 14, color: Color(0xFF94A3B8)),
                ],
              ),
            ),
          ),
        ),
      );
    });
  }

  /// Displays HTTP 429 RateLimitWatchdog card with dismiss and settings shortcut.
  Widget _buildRateLimitWatchdogCard() {
    return Obx(() {
      if (!widget.controller.rateLimitActive.value) {
        return const SizedBox.shrink();
      }
      final prov = widget.controller.rateLimitProvider.value;
      return Container(
        margin: const EdgeInsets.fromLTRB(14, 6, 14, 4),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
        decoration: BoxDecoration(
          color: DesktopTheme.statusWarning.withOpacity(0.12),
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: DesktopTheme.statusWarning.withOpacity(0.5)),
        ),
        child: Row(
          children: [
            const Icon(Icons.speed_outlined, size: 15, color: DesktopTheme.statusWarning),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                DesktopI18n.tr(
                  'RateLimitWatchdog (HTTP 429): превышена квота провайдера "$prov". Повторите позже или переключите провайдер.',
                  'RateLimitWatchdog (HTTP 429): provider "$prov" quota reached. Retry later or switch provider.',
                ),
                style: TextStyle(fontSize: 11.5, color: DesktopTheme.textPrimary),
              ),
            ),
            const SizedBox(width: 8),
            TextButton(
              onPressed: () => widget.onOpenSettings?.call(),
              child: Text(
                DesktopI18n.tr('Провайдеры', 'Providers'),
                style: const TextStyle(fontSize: 11, color: DesktopTheme.accentBrand),
              ),
            ),
            IconButton(
              icon: Icon(Icons.close, size: 14, color: DesktopTheme.textMuted),
              onPressed: widget.controller.dismissRateLimitWatchdog,
              padding: EdgeInsets.zero,
              constraints: const BoxConstraints(minWidth: 24, minHeight: 24),
            ),
          ],
        ),
      );
    });
  }

  /// Opens ContextBreakdownPopover showing token breakdown across prompt components.
  void _showContextBreakdownPopover(BuildContext ctx, ContextBudgetSnapshot budget) {
    Widget row(String label, int tokens) {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 3),
        child: Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Text(label, style: TextStyle(fontSize: 12, color: DesktopTheme.textSecondary)),
            Text(
              '$tokens',
              style: TextStyle(
                fontSize: 12,
                fontFamily: DesktopTheme.fontMono,
                fontWeight: FontWeight.w600,
                color: DesktopTheme.textPrimary,
              ),
            ),
          ],
        ),
      );
    }

    showDialog<void>(
      context: ctx,
      builder: (dialogCtx) => AlertDialog(
        backgroundColor: DesktopTheme.bgSurface,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(10),
          side: BorderSide(color: DesktopTheme.borderSubtle),
        ),
        title: Text(
          DesktopI18n.tr('Детализация контекстного бюджета', 'Context Budget Breakdown'),
          style: TextStyle(fontSize: 14, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary),
        ),
        content: SizedBox(
          width: 320,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              row('System prompt', budget.systemTokens),
              row('KAG / AST', budget.kagAstTokens),
              row('Memory (ob2h)', budget.memoryTokens),
              row('Dialog history', budget.dialogHistoryTokens),
              row('Tool outputs', budget.toolOutputsTokens),
              Divider(color: DesktopTheme.borderSubtle),
              row('Compression saved', budget.compressionSavedTokens),
              row('Total used', budget.totalUsedTokens),
              row('Window limit', budget.maxWindowTokens),
            ],
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(dialogCtx).pop(),
            child: Text(DesktopI18n.tr('Закрыть', 'Close'), style: const TextStyle(color: DesktopTheme.accentBrand)),
          ),
        ],
      ),
    );
  }

  Widget _buildQueuedPromptBar() {
    return Obx(() {
      final queued = widget.controller.queuedPrompt.value;
      if (queued == null || queued.trim().isEmpty) return const SizedBox.shrink();

      final preview = queued.replaceAll(RegExp(r'\s+'), ' ').trim();
      final displayPrompt = preview.length > 75 ? '${preview.substring(0, 75)}…' : preview;

      return Container(
        margin: const EdgeInsets.fromLTRB(14, 6, 14, 4),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
        decoration: BoxDecoration(
          color: DesktopTheme.isDark ? const Color(0xFF161B26) : const Color(0xFFEFF6FF),
          borderRadius: BorderRadius.circular(8),
          border: Border.all(
            color: DesktopTheme.accentBrand.withOpacity(0.4),
            width: 0.9,
          ),
        ),
        child: Row(
          children: [
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
              decoration: BoxDecoration(
                color: DesktopTheme.accentBrand.withOpacity(0.18),
                borderRadius: BorderRadius.circular(4),
              ),
              child: Row(
                mainAxisSize: MainAxisSize.min,
                children: [
                  const Icon(Icons.schedule, size: 12, color: DesktopTheme.accentBrand),
                  const SizedBox(width: 4),
                  Text(
                    DesktopI18n.tr('В очереди', 'Queued'),
                    style: const TextStyle(
                      fontSize: 10,
                      fontWeight: FontWeight.bold,
                      fontFamily: 'Consolas',
                      color: DesktopTheme.accentBrand,
                    ),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 8),
            Text(
              DesktopI18n.tr('Отправится после завершения:', 'Sends after finish:'),
              style: TextStyle(
                fontSize: 11,
                color: DesktopTheme.textMuted,
              ),
            ),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                displayPrompt,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(
                  fontSize: 11.5,
                  color: DesktopTheme.textPrimary,
                  fontFamily: 'Consolas',
                ),
              ),
            ),
            const SizedBox(width: 8),
            Tooltip(
              message: DesktopI18n.tr('Вернуть в поле ввода для правки', 'Return to input field to edit'),
              child: InkWell(
                onTap: widget.controller.editQueuedPrompt,
                borderRadius: BorderRadius.circular(4),
                child: Padding(
                  padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 3),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(Icons.edit_outlined, size: 12, color: DesktopTheme.textSecondary),
                      const SizedBox(width: 4),
                      Text(
                        DesktopI18n.tr('Исправить', 'Edit'),
                        style: TextStyle(fontSize: 11, color: DesktopTheme.textSecondary),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            const SizedBox(width: 4),
            Tooltip(
              message: DesktopI18n.tr(
                'Внедрить уточнение в текущий шаг без полной отмены',
                'Inject clarification into active turn without aborting',
              ),
              child: InkWell(
                onTap: widget.controller.steerQueuedPrompt,
                borderRadius: BorderRadius.circular(4),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(4),
                    border: Border.all(color: DesktopTheme.borderMedium, width: 0.8),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      Icon(Icons.alt_route, size: 12, color: DesktopTheme.textPrimary),
                      const SizedBox(width: 3),
                      Text(
                        DesktopI18n.tr('Уточнить шаг', 'Steer Current Step'),
                        style: TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.w600,
                          color: DesktopTheme.textPrimary,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            const SizedBox(width: 4),
            Tooltip(
              message: DesktopI18n.tr('Остановить текущий шаг и отправить сразу', 'Stop current run and send immediately'),
              child: InkWell(
                onTap: widget.controller.forceSendQueuedPrompt,
                borderRadius: BorderRadius.circular(4),
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 7, vertical: 3),
                  decoration: BoxDecoration(
                    color: DesktopTheme.accentBrand.withOpacity(0.15),
                    borderRadius: BorderRadius.circular(4),
                    border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.4), width: 0.8),
                  ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      const Icon(Icons.bolt, size: 12, color: DesktopTheme.accentBrand),
                      const SizedBox(width: 3),
                      Text(
                        DesktopI18n.tr('Отправить сейчас', 'Send now'),
                        style: const TextStyle(
                          fontSize: 11,
                          fontWeight: FontWeight.bold,
                          color: DesktopTheme.accentBrand,
                        ),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            const SizedBox(width: 4),
            Tooltip(
              message: DesktopI18n.tr('Отменить ожидающий промпт', 'Cancel queued prompt'),
              child: InkWell(
                onTap: widget.controller.cancelQueuedPrompt,
                borderRadius: BorderRadius.circular(4),
                child: Padding(
                  padding: const EdgeInsets.all(3),
                  child: Icon(Icons.close, size: 13, color: DesktopTheme.textMuted),
                ),
              ),
            ),
          ],
        ),
      );
    });
  }

  Widget _buildSendButton() {
    return Obx(() {
      final running = widget.controller.isRunning.value;
      if (running) {
        return Tooltip(
          message: DesktopI18n.tr('Остановить генерацию (Stop)', 'Stop generation'),
          child: InkWell(
            onTap: widget.controller.abortRun,
            borderRadius: BorderRadius.circular(6),
            child: Container(
              width: 30,
              height: 30,
              decoration: BoxDecoration(
                color: const Color(0xFFEF4444).withOpacity(0.18),
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: const Color(0xFFEF4444), width: 1.2),
              ),
              child: const Icon(
                Icons.stop_rounded,
                size: 16,
                color: Color(0xFFEF4444),
              ),
            ),
          ),
        );
      }

      return Tooltip(
        message: DesktopI18n.tr('Отправить сообщение (Enter)', 'Send message (Enter)'),
        child: InkWell(
          onTap: widget.controller.sendMessage,
          borderRadius: BorderRadius.circular(6),
          child: Container(
            width: 30,
            height: 30,
            decoration: BoxDecoration(
              color: DesktopTheme.isDark ? const Color(0xFFE2E8F0) : const Color(0xFF334155),
              borderRadius: BorderRadius.circular(6),
            ),
            child: Icon(
              Icons.arrow_upward,
              size: 16,
              color: DesktopTheme.isDark ? const Color(0xFF0F172A) : Colors.white,
            ),
          ),
        ),
      );
    });
  }

  Widget _buildVoiceInputButton() {
    return Obx(() {
      final hasStt = widget.controller.hasSttModel;
      if (!hasStt) {
        return IconButton(
          icon: const Icon(
            Icons.mic_off_outlined,
            size: 18,
            color: Color(0xFF64748B),
          ),
          tooltip: DesktopI18n.tr(
            'Голосовой ввод недоступен: подключите или настройте STT модель в Настройках',
            'Voice input unavailable: configure or connect an STT model in Settings',
          ),
          onPressed: null,
          splashRadius: 18,
        );
      }
      final active = widget.controller.isVoiceDuplexActive.value;
      return IconButton(
        icon: Icon(
          active ? Icons.mic : Icons.mic_none,
          size: 18,
          color: active ? Colors.redAccent : DesktopTheme.accentBrand,
        ),
        tooltip: active
            ? DesktopI18n.tr('Голосовой ввод активен (нажмите для остановки)', 'Voice input active (click to stop)')
            : (widget.controller.isHandyInstalled.value
                ? DesktopI18n.tr('Голосовой ввод (Handy / STT)', 'Voice input (Handy / STT)')
                : DesktopI18n.tr('Голосовой ввод (микрофон STT)', 'Voice input (STT microphone)')),
        onPressed: () async {
          if (widget.controller.isHandyInstalled.value) {
            try {
              final res = await GatewayHttpClient().toggleHandyTranscription();
              if (!res && mounted) {
                widget.controller.toggleVoiceDuplex();
              }
            } catch (_) {
              widget.controller.toggleVoiceDuplex();
            }
          } else {
            widget.controller.toggleVoiceDuplex();
          }
        },
        splashRadius: 18,
      );
    });
  }

  // Helpers
  Widget _buildProjectChip() {
    final proj = widget.controller.activeProject.value ?? '';
    if (proj.isEmpty) return const SizedBox.shrink();
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurfaceElevated,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Icon(
            DesktopProject.resolveIcon(widget.controller.activeProjectIcon.value),
            size: 12,
            color: () {
              try {
                final clean = widget.controller.activeProjectColor.value.replaceAll('#', '');
                if (clean.length == 6) return Color(int.parse('0xFF$clean'));
              } catch (_) {}
              return DesktopTheme.accentCyan;
            }(),
          ),
          const SizedBox(width: 6),
          Text(proj, style: TextStyle(fontSize: 11, fontFamily: 'Consolas', color: DesktopTheme.textPrimary)),
          const SizedBox(width: 4),
          Icon(Icons.keyboard_arrow_down, size: 13, color: DesktopTheme.textMuted),
        ],
      ),
    );
  }

  Widget _buildBranchChip() {
    final branch = widget.controller.activeBranch.value ?? '';
    if (branch.isEmpty) return const SizedBox.shrink();
    return InkWell(
      onTap: () => setState(() => isGitToolsOpen = !isGitToolsOpen),
      borderRadius: BorderRadius.circular(6),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
        decoration: BoxDecoration(
          color: DesktopTheme.bgSurfaceElevated,
          borderRadius: BorderRadius.circular(6),
          border: Border.all(color: isGitToolsOpen ? DesktopTheme.accentBrand : DesktopTheme.borderSubtle),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            const Icon(FontAwesomeIcons.codeBranch, size: 10, color: DesktopTheme.accentBrand),
            const SizedBox(width: 6),
            Text(branch, style: const TextStyle(fontSize: 11, fontFamily: 'Consolas', color: DesktopTheme.accentBrand)),
            const SizedBox(width: 4),
            Icon(Icons.keyboard_arrow_down, size: 13, color: DesktopTheme.textMuted),
          ],
        ),
      ),
    );
  }

  PopupMenuItem<String> _buildPopupItem(String value, IconData icon, String label) {
    return PopupMenuItem<String>(
      value: value,
      height: 32,
      child: Row(
        children: [
          Icon(icon, size: 15, color: DesktopTheme.textMuted),
          const SizedBox(width: 10),
          Text(label, style: TextStyle(fontSize: 12, fontWeight: FontWeight.w500, color: DesktopTheme.textPrimary)),
        ],
      ),
    );
  }

  PopupMenuItem<PermissionMode> _buildPermissionItem(
    PermissionMode mode,
    IconData icon,
    String title,
    String desc,
    bool isSelected,
  ) {
    return PopupMenuItem<PermissionMode>(
      value: mode,
      height: 48,
      child: Row(
        children: [
          Icon(icon, size: 15, color: isSelected ? DesktopTheme.accentBrand : DesktopTheme.textMuted),
          const SizedBox(width: 10),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                Text(title, style: TextStyle(fontSize: 12, fontWeight: isSelected ? FontWeight.w600 : FontWeight.w500, color: DesktopTheme.textPrimary)),
                Text(desc, style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted)),
              ],
            ),
          ),
          if (isSelected) const Icon(Icons.check, size: 14, color: DesktopTheme.accentBrand),
        ],
      ),
    );
  }

  PopupMenuItem<String> _buildModelItem(String model, bool isSelected) {
    return PopupMenuItem<String>(
      value: model,
      height: 34,
      child: Row(
        children: [
          Text(
            model,
            style: TextStyle(
              fontSize: 12,
              fontWeight: isSelected ? FontWeight.w600 : FontWeight.w500,
              color: isSelected ? DesktopTheme.accentBrand : DesktopTheme.textPrimary,
            ),
          ),
          const Spacer(),
          if (isSelected) const Icon(Icons.check, size: 14, color: DesktopTheme.accentBrand),
        ],
      ),
    );
  }

  PopupMenuItem<String> _buildThoughtItem(String level, bool isSelected) {
    return PopupMenuItem<String>(
      value: level,
      height: 32,
      child: Row(
        children: [
          Text(
            level,
            style: TextStyle(
              fontSize: 12,
              fontWeight: isSelected ? FontWeight.w600 : FontWeight.w500,
              color: isSelected ? DesktopTheme.accentBrand : DesktopTheme.textPrimary,
            ),
          ),
          const Spacer(),
          if (isSelected) const Icon(Icons.check, size: 14, color: DesktopTheme.accentBrand),
        ],
      ),
    );
  }
}
