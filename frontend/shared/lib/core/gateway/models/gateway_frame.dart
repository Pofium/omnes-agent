// Models for OmnesAgent WebSocket Gateway frames.
// Mirrors web/src/types/api.ts and web/src/contexts/turnStream.logic.ts

import 'trajectory_step.dart';
import 'context_budget.dart';
import 'grounding_citation.dart';

export 'trajectory_step.dart';
export 'context_budget.dart';
export 'grounding_citation.dart';
export 'agent_mode.dart';

/// Base sealed class for all frames received over /ws/chat.
sealed class GatewayFrame {
  final String type;
  const GatewayFrame(this.type);

  factory GatewayFrame.fromJson(Map<String, dynamic> json) {
    final type = json['type'] as String? ?? 'unknown';
    switch (type) {
      case 'chunk':
      case 'agent_chunk':
        return ChunkFrame(
          content: json['content'] as String? ?? json['delta'] as String? ?? '',
        );
      case 'thinking':
      case 'thinking_chunk':
        return ThinkingFrame(
          content: json['content'] as String? ?? json['delta'] as String? ?? '',
        );
      case 'trajectory_step':
        return TrajectoryStepFrame(
          step: TrajectoryStep.fromJson(json),
        );
      case 'context_budget_update':
        return ContextBudgetFrame(
          budget: ContextBudgetSnapshot.fromJson(
            json['snapshot'] as Map<String, dynamic>? ?? json,
          ),
        );
      case 'grounding_citation':
        return GroundingCitationFrame(
          citation: GroundingCitation.fromJson(json),
        );
      case 's1_event':
        return S1EventFrame(
          status: json['status'] as String? ?? '',
          ready: json['ready'] as bool? ?? false,
          model: json['model'] as String?,
          downloadProgress: (json['download_progress'] as num?)?.toDouble(),
          payload: json,
        );
      case 'chunk_reset':
        return const ChunkResetFrame();
      case 'tool_call':
        return ToolCallFrame(
          id: json['id'] as String?,
          name: json['name'] as String? ?? '',
          args: json['args'],
        );
      case 'tool_result':
        return ToolResultFrame(
          id: json['id'] as String?,
          name: json['name'] as String?,
          output: json['output'] as String? ?? '',
        );
      case 'done':
        return DoneFrame(
          fullResponse: json['full_response'] as String? ?? '',
          content: json['content'] as String?,
          maxContextTokens: json['max_context_tokens'] as int?,
        );
      case 'message':
        return MessageFrame(
          content: json['content'] as String? ?? '',
          fullResponse: json['full_response'] as String?,
        );
      case 'aborted':
        return AbortedFrame(
          reason: json['reason'] as String?,
        );
      case 'error':
        return ErrorFrame(
          message: json['message'] as String? ?? json['error'] as String? ?? 'Unknown error',
          code: json['code'] as String?,
        );
      case 'budget_warning':
        return BudgetWarningFrame(
          currentUsd: (json['current_usd'] as num?)?.toDouble() ?? 0.0,
          limitUsd: (json['limit_usd'] as num?)?.toDouble() ?? 0.0,
          period: json['period'] as String? ?? '',
        );
      case 'approval_request':
        return ApprovalRequestFrame(
          requestId: json['request_id'] as String? ?? '',
          toolName: (json['tool'] ?? json['tool_name']) as String? ?? 'tool',
          argumentsSummary: json['arguments_summary'] as String? ?? json['arguments']?.toString() ?? '',
          arguments: json['arguments'] is Map
              ? Map<String, dynamic>.from(json['arguments'] as Map)
              : null,
          timeoutSecs: json['timeout_secs'] as int?,
        );
      case 'ask_user':
        return AskUserFrame(
          requestId: json['request_id'] as String? ?? '',
          prompt: json['prompt'] as String? ?? '',
          options: (json['options'] as List?)?.map((e) => e.toString()).toList() ?? const [],
          timeoutSecs: json['timeout_secs'] as int?,
        );
      case 'session_title_updated':
        return SessionTitleUpdatedFrame(
          sessionId: json['session_id'] as String? ?? '',
          title: json['title'] as String? ?? '',
        );
      case 'session_meta':
        return SessionMetaFrame(
          mode: json['mode'] as String? ?? 'chat',
          showTodoWidget: json['show_todo_widget'] as bool? ?? false,
          showSessionTimeline: json['show_session_timeline'] as bool? ?? false,
          autoContinueActive: json['auto_continue_active'] as bool? ?? true,
        );
      case 'mode_changed':
        return ModeChangedFrame(
          oldMode: json['old_mode'] as String? ?? '',
          newMode: json['new_mode'] as String? ?? 'chat',
          showTodoWidget: json['show_todo_widget'] as bool? ?? false,
          reason: json['reason'] as String?,
        );
      case 'ralph_phase_progress':
        return RalphProgressFrame(
          taskId: json['task_id'] as String? ?? '',
          phase: json['phase'] as String? ?? '',
          description: json['description'] as String? ?? '',
          completedSteps: json['completed_steps'] as int? ?? 0,
          totalSteps: json['total_steps'] as int? ?? 0,
        );
      case 's1_download_progress':
        return S1EventFrame(
          status: json['status'] as String? ?? 'downloading',
          ready: json['ready'] as bool? ?? false,
          model: json['model'] as String?,
          downloadProgress: (json['progress'] as num?)?.toDouble() ??
              (json['download_progress'] as num?)?.toDouble(),
          payload: json,
        );
      case 'subagent_spawn':
        return SubagentSpawnFrame(
          sessionId: json['session_id'] as String? ?? '',
          parentId: json['parent_id'] as String? ?? '',
          role: json['role'] as String? ?? 'subagent',
          title: json['title'] as String?,
        );
      case 'subagent_status_changed':
        return SubagentStatusChangedFrame(
          sessionId: json['session_id'] as String? ?? '',
          parentId: json['parent_id'] as String?,
          status: json['status'] as String? ?? 'working',
        );
      case 'session_start':
      case 'connected':
        return ConnectedFrame(
          sessionId: json['session_id'] as String?,
          resumed: json['resumed'] as bool? ?? false,
        );
      default:
        return UnknownFrame(type, json);
    }
  }
}

/// A delta chunk of the model response.
class ChunkFrame extends GatewayFrame {
  final String content;
  const ChunkFrame({required this.content}) : super('chunk');
}

/// A delta chunk of reasoning / chain-of-thought.
class ThinkingFrame extends GatewayFrame {
  final String content;
  const ThinkingFrame({required this.content}) : super('thinking');
}

/// Signals that prior chunk deltas are being replaced by an authoritative answer.
class ChunkResetFrame extends GatewayFrame {
  const ChunkResetFrame() : super('chunk_reset');
}

/// Tool invocation initiated by the agent.
class ToolCallFrame extends GatewayFrame {
  final String? id;
  final String name;
  final dynamic args;
  const ToolCallFrame({this.id, required this.name, this.args}) : super('tool_call');
}

/// Result of a tool execution.
class ToolResultFrame extends GatewayFrame {
  final String? id;
  final String? name;
  final String output;
  const ToolResultFrame({this.id, this.name, required this.output}) : super('tool_result');
}

/// Terminal completion frame of a turn.
class DoneFrame extends GatewayFrame {
  final String fullResponse;
  final String? content;
  final int? maxContextTokens;
  const DoneFrame({required this.fullResponse, this.content, this.maxContextTokens}) : super('done');
}

/// Complete assistant message frame.
class MessageFrame extends GatewayFrame {
  final String content;
  final String? fullResponse;
  const MessageFrame({required this.content, this.fullResponse}) : super('message');
}

/// Generation was aborted by client or system.
class AbortedFrame extends GatewayFrame {
  final String? reason;
  const AbortedFrame({this.reason}) : super('aborted');
}

/// An error reported by the gateway.
class ErrorFrame extends GatewayFrame {
  final String message;
  final String? code;
  const ErrorFrame({required this.message, this.code}) : super('error');
}

/// Connected/handshake frame.
class ConnectedFrame extends GatewayFrame {
  final String? sessionId;
  final bool resumed;
  const ConnectedFrame({this.sessionId, required this.resumed}) : super('connected');
}

/// Fallback for unhandled or experimental frame types.
class UnknownFrame extends GatewayFrame {
  final Map<String, dynamic> raw;
  const UnknownFrame(super.type, this.raw);
}

/// Recorded spend has reached `cost.warn_at_percent` of a shared daily or
/// monthly limit. Emitted at most once per turn; the turn keeps running.
class BudgetWarningFrame extends GatewayFrame {
  /// Spend recorded in [period] before the next provider call.
  final double currentUsd;

  /// Configured limit for [period].
  final double limitUsd;

  /// Which limit is near: `day` or `month` (backend snake_case), empty when
  /// the gateway omitted it.
  final String period;

  const BudgetWarningFrame({
    required this.currentUsd,
    required this.limitUsd,
    required this.period,
  }) : super('budget_warning');
}

/// A human-in-the-loop approval request for tool execution.
class ApprovalRequestFrame extends GatewayFrame {
  final String requestId;
  final String toolName;
  final String argumentsSummary;
  final Map<String, dynamic>? arguments;
  final int? timeoutSecs;

  const ApprovalRequestFrame({
    required this.requestId,
    required this.toolName,
    required this.argumentsSummary,
    this.arguments,
    this.timeoutSecs,
  }) : super('approval_request');
}

/// Interactive question/escalation prompt awaiting an operator response (#12886).
class AskUserFrame extends GatewayFrame {
  final String requestId;
  final String prompt;
  final List<String> options;
  final int? timeoutSecs;

  const AskUserFrame({
    required this.requestId,
    required this.prompt,
    this.options = const [],
    this.timeoutSecs,
  }) : super('ask_user');
}

/// Emitted when the gateway generates or updates a conversation title (#13174).
class SessionTitleUpdatedFrame extends GatewayFrame {
  final String sessionId;
  final String title;

  const SessionTitleUpdatedFrame({
    required this.sessionId,
    required this.title,
  }) : super('session_title_updated');
}

/// Metadata describing the session profile (mode, UI flags, auto-continue).
class SessionMetaFrame extends GatewayFrame {
  final String mode;
  final bool showTodoWidget;
  final bool showSessionTimeline;
  final bool autoContinueActive;

  const SessionMetaFrame({
    required this.mode,
    required this.showTodoWidget,
    required this.showSessionTimeline,
    required this.autoContinueActive,
  }) : super('session_meta');
}

/// Emitted when session escalates (e.g. Chat -> Task).
class ModeChangedFrame extends GatewayFrame {
  final String oldMode;
  final String newMode;
  final bool showTodoWidget;
  final String? reason;

  const ModeChangedFrame({
    required this.oldMode,
    required this.newMode,
    required this.showTodoWidget,
    this.reason,
  }) : super('mode_changed');
}

/// Autonomous engineering progress emitted by Ralph loop.
class RalphProgressFrame extends GatewayFrame {
  final String taskId;
  final String phase;
  final String description;
  final int completedSteps;
  final int totalSteps;

  const RalphProgressFrame({
    required this.taskId,
    required this.phase,
    required this.description,
    required this.completedSteps,
    required this.totalSteps,
  }) : super('ralph_phase_progress');
}

/// Emitted for each atomic step in the agent execution trajectory.
class TrajectoryStepFrame extends GatewayFrame {
  final TrajectoryStep step;
  const TrajectoryStepFrame({required this.step}) : super('trajectory_step');
}

/// Dynamic context budget update frame.
class ContextBudgetFrame extends GatewayFrame {
  final ContextBudgetSnapshot budget;
  const ContextBudgetFrame({required this.budget}) : super('context_budget_update');
}

/// Structured grounding citation.
class GroundingCitationFrame extends GatewayFrame {
  final GroundingCitation citation;
  const GroundingCitationFrame({required this.citation}) : super('grounding_citation');
}

/// S1 System One status / weight download event.
class S1EventFrame extends GatewayFrame {
  final String status;
  final bool ready;
  final String? model;
  final double? downloadProgress;
  final Map<String, dynamic> payload;
  const S1EventFrame({
    required this.status,
    this.ready = false,
    this.model,
    this.downloadProgress,
    this.payload = const {},
  }) : super('s1_event');
}

/// Emitted when a parent turn spawns a child sub-agent session.
class SubagentSpawnFrame extends GatewayFrame {
  final String sessionId;
  final String parentId;
  final String role;
  final String? title;
  const SubagentSpawnFrame({
    required this.sessionId,
    required this.parentId,
    required this.role,
    this.title,
  }) : super('subagent_spawn');
}

/// Emitted when a child sub-agent transitions lifecycle status.
class SubagentStatusChangedFrame extends GatewayFrame {
  final String sessionId;
  final String? parentId;
  final String status;
  const SubagentStatusChangedFrame({
    required this.sessionId,
    this.parentId,
    required this.status,
  }) : super('subagent_status_changed');
}

