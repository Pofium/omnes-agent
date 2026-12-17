import 'package:flutter_test/flutter_test.dart';
import 'package:omnes_shared/core/gateway/models/gateway_frame.dart';

void main() {
  group('Wave 10 WS GatewayFrame parsing', () {
    test('ApprovalRequestFrame parses redacted arguments (#12883)', () {
      final frame = GatewayFrame.fromJson({
        'type': 'approval_request',
        'request_id': 'req-1',
        'tool': 'http_request',
        'arguments_summary': 'POST https://api.example.com',
        'arguments': {'url': 'https://api.example.com', 'api_key': '[REDACTED]'},
        'timeout_secs': 120,
      });
      expect(frame, isA<ApprovalRequestFrame>());
      final approval = frame as ApprovalRequestFrame;
      expect(approval.requestId, 'req-1');
      expect(approval.toolName, 'http_request');
      expect(approval.arguments?['api_key'], '[REDACTED]');
      expect(approval.timeoutSecs, 120);
    });

    test('AskUserFrame parses prompt and options (#12886)', () {
      final frame = GatewayFrame.fromJson({
        'type': 'ask_user',
        'request_id': 'ask-1',
        'prompt': 'Deploy to staging or production?',
        'options': ['staging', 'production'],
        'timeout_secs': 90,
      });
      expect(frame, isA<AskUserFrame>());
      final ask = frame as AskUserFrame;
      expect(ask.requestId, 'ask-1');
      expect(ask.prompt, 'Deploy to staging or production?');
      expect(ask.options, ['staging', 'production']);
      expect(ask.timeoutSecs, 90);
    });

    test('SessionTitleUpdatedFrame parses sessionId and title (#13174)', () {
      final frame = GatewayFrame.fromJson({
        'type': 'session_title_updated',
        'session_id': 'sess-42',
        'title': 'Refactor gateway WS frames',
      });
      expect(frame, isA<SessionTitleUpdatedFrame>());
      final titleFrame = frame as SessionTitleUpdatedFrame;
      expect(titleFrame.sessionId, 'sess-42');
      expect(titleFrame.title, 'Refactor gateway WS frames');
    });
  });
}
