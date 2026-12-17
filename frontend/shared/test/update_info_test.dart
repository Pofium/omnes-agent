import 'package:flutter_test/flutter_test.dart';
import 'package:omnes_shared/omnes_shared.dart';

void main() {
  test('UpdateCheckResult parses GitHub Release manifest payload', () {
    final res = UpdateCheckResult.fromJson({
      'ok': true,
      'current_version': '0.8.4',
      'latest_version': '0.9.0',
      'update_available': true,
      'notes_url': 'https://github.com/Pofium/omnes-agent/releases/tag/v0.9.0',
      'notes': 'Release notes',
      'asset': {
        'name': 'OmnesAgent-Setup-v0.9.0-x64.exe',
        'sha256': 'abc123',
      },
    });
    expect(res.ok, isTrue);
    expect(res.updateAvailable, isTrue);
    expect(res.latestVersion, '0.9.0');
    expect(res.assetName, 'OmnesAgent-Setup-v0.9.0-x64.exe');
    expect(res.assetSha256, 'abc123');
  });

  test('UpdateApplyResult parses verified staged artifact response', () {
    final res = UpdateApplyResult.fromJson({
      'ok': true,
      'verified_sha256': true,
      'version': '0.9.0',
      'staged_path': r'C:\Users\me\.omnesagent\updates\OmnesAgent-Setup-v0.9.0-x64.exe',
    });
    expect(res.ok, isTrue);
    expect(res.verifiedSha256, isTrue);
    expect(res.stagedPath, contains('OmnesAgent-Setup-v0.9.0-x64.exe'));
  });
}
