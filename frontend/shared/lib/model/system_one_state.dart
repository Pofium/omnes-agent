// State model for the local System One (Laya) inference layer (SPEC-omnes-roadmap-v1 Module 2).

/// Represents current status, download progress, and feature toggles for System One (Laya).
class SystemOneState {
  final String provider;
  final String status;
  final double progress;
  final String? localPath;
  final String? model;
  final bool ready;
  final Map<String, bool> moduleToggles;

  const SystemOneState({
    this.provider = 'Off',
    this.status = 'idle',
    this.progress = 0.0,
    this.localPath,
    this.model,
    this.ready = false,
    this.moduleToggles = const <String, bool>{
      'channel_intent': false,
      'compaction': false,
      'memory_rerank': false,
      'tool_gate': false,
      'router': false,
    },
  });

  factory SystemOneState.fromJson(Map<String, dynamic> json) {
    final rawFeatures = json['features'];
    final toggles = <String, bool>{
      'channel_intent': false,
      'compaction': false,
      'memory_rerank': false,
      'tool_gate': false,
      'router': false,
    };
    if (rawFeatures is Map) {
      for (final entry in rawFeatures.entries) {
        toggles[entry.key.toString()] = entry.value == true;
      }
    }
    final ready = json['ready'] == true;
    final weightsPresent = json['weights_present'] == true;
    final status = json['status'] as String? ??
        (ready ? 'ready' : (weightsPresent ? 'loaded' : 'idle'));
    final progressNum = json['progress'] ?? json['download_progress'];
    final progress = progressNum is num
        ? progressNum.toDouble().clamp(0.0, 1.0)
        : (ready ? 1.0 : 0.0);

    return SystemOneState(
      provider: json['provider'] as String? ?? 'Off',
      status: status,
      progress: progress,
      localPath: json['model_path'] as String? ?? json['local_path'] as String?,
      model: json['model'] as String?,
      ready: ready,
      moduleToggles: toggles,
    );
  }

  SystemOneState copyWith({
    String? provider,
    String? status,
    double? progress,
    String? localPath,
    String? model,
    bool? ready,
    Map<String, bool>? moduleToggles,
  }) {
    return SystemOneState(
      provider: provider ?? this.provider,
      status: status ?? this.status,
      progress: progress ?? this.progress,
      localPath: localPath ?? this.localPath,
      model: model ?? this.model,
      ready: ready ?? this.ready,
      moduleToggles: moduleToggles ?? this.moduleToggles,
    );
  }
}
