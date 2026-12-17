// DTOs for GitHub Releases self-update check and apply endpoints (SPEC-packaging-and-updates-v1 Module 5).

/// Result of `GET /api/v1/system/update/check`.
class UpdateCheckResult {
  final bool ok;
  final String currentVersion;
  final String? latestVersion;
  final bool updateAvailable;
  final String? notesUrl;
  final String notes;
  final String? assetName;
  final String? assetSha256;
  final String? error;

  const UpdateCheckResult({
    required this.ok,
    required this.currentVersion,
    this.latestVersion,
    this.updateAvailable = false,
    this.notesUrl,
    this.notes = '',
    this.assetName,
    this.assetSha256,
    this.error,
  });

  factory UpdateCheckResult.fromJson(Map<String, dynamic> json) {
    final asset = json['asset'];
    String? assetName;
    String? assetSha;
    if (asset is Map) {
      assetName = asset['name'] as String?;
      assetSha = asset['sha256'] as String?;
    }
    return UpdateCheckResult(
      ok: json['ok'] == true,
      currentVersion: json['current_version'] as String? ?? 'unknown',
      latestVersion: json['latest_version'] as String?,
      updateAvailable: json['update_available'] == true,
      notesUrl: json['notes_url'] as String?,
      notes: json['notes'] as String? ?? '',
      assetName: assetName,
      assetSha256: assetSha,
      error: json['error'] as String?,
    );
  }
}

/// Result of `POST /api/v1/system/update/apply`.
class UpdateApplyResult {
  final bool ok;
  final bool verifiedSha256;
  final String? version;
  final String? stagedPath;
  final String? error;

  const UpdateApplyResult({
    required this.ok,
    this.verifiedSha256 = false,
    this.version,
    this.stagedPath,
    this.error,
  });

  factory UpdateApplyResult.fromJson(Map<String, dynamic> json) {
    return UpdateApplyResult(
      ok: json['ok'] == true,
      verifiedSha256: json['verified_sha256'] == true,
      version: json['version'] as String?,
      stagedPath: json['staged_path'] as String?,
      error: json['error'] as String?,
    );
  }
}
