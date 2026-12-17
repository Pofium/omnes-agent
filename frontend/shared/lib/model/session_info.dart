// Models for Gateway Sessions and History Messages

import 'subagent_status.dart';

class SessionInfo {
  final String sessionId;
  final String agentAlias;
  final String? workspaceDir;
  final String previewText;
  final String? name;
  final DateTime createdAt;
  final DateTime lastActivity;
  final int messageCount;
  final String? parentId;
  final SubAgentStatus? subAgentStatus;

  SessionInfo({
    required this.sessionId,
    required this.agentAlias,
    this.workspaceDir,
    this.previewText = '',
    this.name,
    required this.createdAt,
    required this.lastActivity,
    required this.messageCount,
    this.parentId,
    this.subAgentStatus,
  });

  String get formattedLastActivity {
    final diff = DateTime.now().difference(lastActivity);
    if (diff.inMinutes < 1) return 'только что';
    if (diff.inHours < 1) return '${diff.inMinutes} мин. назад';
    if (diff.inDays < 1) return '${diff.inHours} ч. назад';
    if (diff.inDays < 7) return '${diff.inDays} дн. назад';
    return '${lastActivity.day}.${lastActivity.month}.${lastActivity.year}';
  }

  factory SessionInfo.fromJson(Map<String, dynamic> json) {
    DateTime parseDate(dynamic val) {
      if (val is String) {
        return DateTime.tryParse(val) ?? DateTime.now();
      }
      return DateTime.now();
    }

    final nameStr = (json['name'] ?? json['session_name'] ?? json['title']) as String?;
    final rawPreview = json['preview_text'] as String? ?? json['preview'] as String? ?? '';
    final effectivePreview = (nameStr != null && nameStr.trim().isNotEmpty)
        ? nameStr.trim()
        : rawPreview;

    return SessionInfo(
      sessionId: json['session_id'] as String? ?? '',
      agentAlias: json['agent_alias'] as String? ?? 'chief',
      workspaceDir: json['workspace_dir'] as String? ?? json['workspaceDir'] as String?,
      previewText: effectivePreview,
      name: nameStr,
      createdAt: parseDate(json['created_at']),
      lastActivity: parseDate(json['last_activity']),
      messageCount: json['message_count'] as int? ?? 0,
      parentId: json['parent_id'] as String? ?? json['parentId'] as String?,
      subAgentStatus: SubAgentStatus.tryParse(
        json['subagent_status'] as String? ?? json['subAgentStatus'] as String?,
      ),
    );
  }
}

class SessionHistoryMessage {
  final String role;
  final String content;
  final DateTime? createdAt;

  SessionHistoryMessage({
    required this.role,
    required this.content,
    this.createdAt,
  });

  factory SessionHistoryMessage.fromJson(Map<String, dynamic> json) {
    DateTime? dt;
    if (json['created_at'] != null) {
      dt = DateTime.tryParse(json['created_at'] as String);
    }
    return SessionHistoryMessage(
      role: json['role'] as String? ?? 'assistant',
      content: json['content'] as String? ?? '',
      createdAt: dt,
    );
  }
}
