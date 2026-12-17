import 'package:flutter_test/flutter_test.dart';
import 'package:omnes_shared/omnes_shared.dart';

void main() {
  test('SystemOneState parses /api/v1/s1/status payload', () {
    final s1 = SystemOneState.fromJson({
      'provider': 'Local',
      'model': 'laya-v1',
      'model_path': '/models/laya.safetensors',
      'weights_present': true,
      'ready': true,
      'features': {
        'channel_intent': true,
        'compaction': true,
        'memory_rerank': false,
        'tool_gate': true,
        'router': true,
      },
    });
    expect(s1.provider, 'Local');
    expect(s1.ready, isTrue);
    expect(s1.status, 'ready');
    expect(s1.progress, 1.0);
    expect(s1.moduleToggles['channel_intent'], isTrue);
    expect(s1.moduleToggles['memory_rerank'], isFalse);
  });

  test('GatewayFrame parses subagent_spawn, subagent_status_changed, and s1_download_progress', () {
    final spawn = GatewayFrame.fromJson({
      'type': 'subagent_spawn',
      'session_id': 'sub_1',
      'parent_id': 'sess_root',
      'role': 'researcher',
      'title': 'Audit crate',
    });
    expect(spawn, isA<SubagentSpawnFrame>());
    expect((spawn as SubagentSpawnFrame).parentId, 'sess_root');

    final changed = GatewayFrame.fromJson({
      'type': 'subagent_status_changed',
      'session_id': 'sub_1',
      'status': 'waiting_input',
    });
    expect(changed, isA<SubagentStatusChangedFrame>());
    expect(SubAgentStatus.tryParse((changed as SubagentStatusChangedFrame).status), SubAgentStatus.waitingInput);

    final progress = GatewayFrame.fromJson({
      'type': 's1_download_progress',
      'status': 'downloading',
      'progress': 0.42,
    });
    expect(progress, isA<S1EventFrame>());
    expect((progress as S1EventFrame).downloadProgress, closeTo(0.42, 0.001));
  });
}
