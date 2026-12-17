// Lifecycle state of a spawned sub-agent session (SPEC-omnes-roadmap-v1 Module 2).

/// Execution status of a child/sub-agent session shown in the sidebar hierarchy.
enum SubAgentStatus {
  working,
  waitingInput,
  completed,
  failed;

  static SubAgentStatus? tryParse(String? raw) {
    if (raw == null || raw.isEmpty) return null;
    switch (raw.trim().toLowerCase()) {
      case 'working':
      case 'running':
        return SubAgentStatus.working;
      case 'waiting_input':
      case 'waitinginput':
      case 'waiting':
        return SubAgentStatus.waitingInput;
      case 'completed':
      case 'done':
        return SubAgentStatus.completed;
      case 'failed':
      case 'error':
        return SubAgentStatus.failed;
      default:
        return null;
    }
  }
}
