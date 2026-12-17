# Spec: Кроссплатформенные установщики (Windows, macOS, Linux `.deb`/Flatpak, Server/Web) и система обновлений из GitHub Releases — V1

- **Статус:** `proposed` (ожидает утверждения владельцем перед переходом к реализации)
- **Дата:** 2026-12-17
- **Ветка разработки:** `feat/omnes-roadmap-v1` (или отдельная `feat/packaging-updates-v1` после утверждения)
- **Связанные записи `ob2h`:** `omnes.specs.packaging_updates_v1_proposed_2026_12_17`, `omnes.roadmap_v1.v1_closed_2026_12_17`
- **Что уже есть в репозитории (база для V1):**
  - Windows Desktop: [packaging/windows/omnesagent.iss](packaging/windows/omnesagent.iss) и [packaging/windows/build_installer.ps1](packaging/windows/build_installer.ps1) (Inno Setup `.exe` + portable `.zip` + `SHA256SUMS.txt`).
  - Linux Server/Web (VPS): [scripts/vps_install.sh](scripts/vps_install.sh) и [scripts/omnesagent-update.sh](scripts/omnesagent-update.sh) (сейчас собирают из исходников на VPS — в этой спеке переводятся на быструю установку/обновление из предсобранных GitHub Releases с сохранением `--from-source` как fallback).

---

## 1. Objective (Цель и ценность)

Обеспечить «коробочную» установку и безопасное обновление **OmnesAgent** на всех целевых платформах без требования устанавливать Rust/Flutter у пользователя или на VPS:
1. **Desktop-установщики:**
   - **Windows (x64):** `OmnesAgent-Setup-v<ver>-x64.exe` (Inno Setup) + portable `.zip`.
   - **macOS (`arm64`, `x86_64`):** `OmnesAgent-v<ver>-macos-<arch>.dmg` (`.app` bundle со встроенным `bin/omnesagent`) + `.zip` (`ditto --norsrc --noextattr` для автообновлений).
   - **Linux Desktop (`.deb` и Flatpak):** `omnesagent-desktop_<ver>_amd64.deb` (Debian/Ubuntu) и `OmnesAgent-v<ver>-x86_64.flatpak` (Flathub-совместимый манифест `org.omnesproducts.OmnesAgent.yml`).
2. **Серверная / Web-версия (Linux VPS `amd64`/`arm64`):**
   - Предсобранный архив `omnesagent-server-v<ver>-linux-<arch>.tar.gz` (`bin/omnesagent` + собранный `web_dist/` + шаблоны `systemd`/`nginx`) и однострочная установка/обновление через `vps_install.sh --from-release` и `omnesagent-update.sh --from-release`.
3. **Единая система обновлений с GitHub Releases:**
   - Проверка новых версий через GitHub Releases (`latest.json` + `SHA256SUMS.txt`), строгая fail-closed проверка SHA-256, ручное подтверждение пользователем (никакого скрытого автоприменения), атомарное обновление и автоматический откат при провале healthcheck.

**Явные допущения (Explicit Assumptions):**
1. Целевой репозиторий релизов GitHub по умолчанию: `Pofium/omnes-agent` (переопределяется через `OMNES_UPDATE_REPO` или секцию `[updates]` в `config.toml`).
2. Приложение **никогда** не устанавливает обновления молча в фоне без явного подтверждения пользователя (проверка может выполняться автоматически или по кнопке, применение — строго по действию пользователя).
3. Подпись кода (Windows EV/OV Authenticode, Apple Developer ID + `notarytool`) поддерживается опционально через секреты CI; без секретов собираются валидные неподписанные/ad-hoc артефакты с обязательной проверкой `SHA256SUMS.txt`.
4. Пользовательские данные (`~/.omnesagent` на Desktop и `/var/lib/omnesagent` на Server/VPS) **никогда** не удаляются при обновлении и сохраняются при деинсталляции.

---

## 2. Capability Map & Build Order (Карта модулей)

| Module ID | Ответственность | Зависит от | Приоритет |
| --- | --- | --- | --- |
| `release-manifest` | Единая схема артефактов, генератор `latest.json` + `SHA256SUMS.txt` и GitHub Actions workflow `.github/workflows/release.yml` (матрица Windows / macOS / Linux `.deb`+Flatpak / Server `.tar.gz`) | — | **P0** |
| `desktop-installers` | Скрипты и манифесты упаковки: **macOS** (`.app` + `.dmg` + `.zip`), **Linux `.deb`**, **Linux Flatpak** (`org.omnesproducts.OmnesAgent.yml` + `.metainfo.xml`), унификация с существующим **Windows** `packaging/windows/` | `release-manifest` | **P1** |
| `server-web-installer` | Упаковщик `packaging/server/build_server_bundle.sh` (`omnesagent-server-v<ver>-linux-{amd64,arm64}.tar.gz`) + перевод `scripts/vps_install.sh` и `scripts/omnesagent-update.sh` на установку/обновление с GitHub Releases (с проверкой SHA-256 и откатом) | `release-manifest` | **P1** |
| `self-update-engine` | Backend-модуль обновлений в `omnesagent-gateway` (`GET /api/v1/system/update/check`, `POST /api/v1/system/update/apply`, `POST /api/v1/system/update/rollback`) + CLI `omnesagent update check|apply` с fail-closed SHA-256 и атомарным swap | `release-manifest` | **P1** |
| `update-ui` | Подключение вкладки «Версия и обновления» (`_buildVersionSection`) в `frontend/desktop` и `frontend/web` к API обновлений (release notes, бейдж проверки SHA-256, прогресс, кнопка обновления и перезапуска, без emoji) | `self-update-engine` | **P2** |

**Порядок сборки:** `release-manifest` → (`desktop-installers`, `server-web-installer`, `self-update-engine`) → `update-ui`.

---

## 3. Tech Stack

- **CI/CD & Releases:** GitHub Actions (`.github/workflows/release.yml`), `gh` / GitHub Releases API, единый JSON-манифест `latest.json` + `SHA256SUMS.txt`.
- **Windows:** Inno Setup 6 (`ISCC.exe`), PowerShell (`packaging/windows/build_installer.ps1`), опционально `signtool.exe`.
- **macOS:** `flutter build macos --release`, `cargo build --release`, `hdiutil` (`.dmg`), `ditto --norsrc --noextattr` (`.zip`), опционально `codesign` + `xcrun notarytool`.
- **Linux Desktop:** `dpkg-deb` (`.deb`), `flatpak-builder` + `flatpak build-bundle` (`.flatpak`), Freedesktop `.desktop` + AppStream `.metainfo.xml`.
- **Linux Server/Web:** `tar.gz`, `systemd`, `nginx`, `bash` (`set -euo pipefail`), `sha256sum`, `curl`.
- **Self-Update Engine:** Rust (`omnesagent-gateway` + `reqwest` + `sha2` + `semver`, всё уже есть в `backend/Cargo.lock`).
- **Update UI:** Flutter (`frontend/shared`, `frontend/desktop`, `frontend/web`), `UiIcon` (SVG), `DesktopTheme.*`.

---

## 4. Commands (Исполняемые команды)

```powershell
# Локальная сборка Windows-установщика и portable ZIP:
.\packaging\windows\build_installer.ps1

# Локальная сборка Linux .deb / Flatpak / Server bundle (на Linux/WSL/CI):
bash packaging/linux/deb/build_deb.sh
bash packaging/linux/flatpak/build_flatpak.sh
bash packaging/server/build_server_bundle.sh

# Локальная сборка macOS .dmg + .zip (на macOS/CI):
bash packaging/macos/build_dmg.sh

# Установка и обновление серверной (Web) версии на VPS из GitHub Releases:
sudo ./scripts/vps_install.sh --from-release --domain agent.example.com --email admin@example.com
sudo ./scripts/omnesagent-update.sh --from-release

# Проверка и применение обновлений через CLI и тесты backend:
cargo test --offline -p omnesagent-gateway --lib -- update
cargo run --offline --bin omnesagent -- update check
```

---

## 5. Project Structure

```text
.github/
  workflows/
    release.yml                      → Мультиплатформенная сборка и публикация GitHub Release по тегу v*
packaging/
  release_manifest.py / .rs          → Генератор latest.json + SHA256SUMS.txt
  windows/
    omnesagent.iss                   → Inno Setup 6 (уже реализовано)
    build_installer.ps1              → Windows .exe + portable .zip + SHA256SUMS (уже реализовано)
  macos/
    Info.plist.tmpl                  → Метаданные OmnesAgent.app (CFBundleIdentifier, версия)
    build_dmg.sh                     → Сборка .app (с bin/omnesagent) → .dmg + ditto .zip
  linux/
    deb/
      control.tmpl                   → DEBIAN/control (зависимости GTK3/WebKit/libayatana)
      postinst / prerm               → Хуки обновления desktop-database и иконок
      omnesagent.desktop             → Freedesktop ярлык
      build_deb.sh                   → Сборка omnesagent-desktop_<ver>_amd64.deb
    flatpak/
      org.omnesproducts.OmnesAgent.yml         → Flatpak-манифест
      org.omnesproducts.OmnesAgent.metainfo.xml → AppStream метаданные
      build_flatpak.sh               → Сборка OmnesAgent-v<ver>-x86_64.flatpak
  server/
    omnesagent.service.tmpl          → systemd unit (Restart=on-failure, ReadWritePaths=/var/lib/omnesagent)
    nginx.conf.tmpl                  → Nginx reverse proxy (Web ADE + /api + /ws)
    build_server_bundle.sh           → Сборка omnesagent-server-v<ver>-linux-{amd64,arm64}.tar.gz
scripts/
  vps_install.sh                     → Поддержка --from-release (default) и --from-source
  omnesagent-update.sh               → Zero-downtime обновление с GitHub Releases + откат
backend/crates/omnesagent-gateway/src/
  api_update.rs                      → GET /api/v1/system/update/check, POST .../apply, .../rollback
frontend/
  shared/lib/model/update_info.dart  → DTO UpdateCheckResult / UpdateApplyResult
  desktop/ & web/                    → Вкладка «Версия и обновления» в desktop_settings_dialog.dart
```

---

## 6. Code Style & Release Manifest Contract

Единый формат `latest.json`, публикуемый в каждом GitHub Release:
```json
{
  "version": "0.9.0",
  "tag": "v0.9.0",
  "published_at": "2026-12-20T12:00:00Z",
  "notes_url": "https://github.com/Pofium/omnes-agent/releases/tag/v0.9.0",
  "notes": "## Что нового\n- ...",
  "assets": {
    "windows-x64-installer": { "name": "OmnesAgent-Setup-v0.9.0-x64.exe", "url": "...", "sha256": "..." },
    "windows-x64-portable":  { "name": "OmnesAgent-portable-v0.9.0-win-x64.zip", "url": "...", "sha256": "..." },
    "macos-arm64-dmg":       { "name": "OmnesAgent-v0.9.0-macos-arm64.dmg", "url": "...", "sha256": "..." },
    "macos-x64-dmg":         { "name": "OmnesAgent-v0.9.0-macos-x64.dmg", "url": "...", "sha256": "..." },
    "linux-x64-deb":         { "name": "omnesagent-desktop_0.9.0_amd64.deb", "url": "...", "sha256": "..." },
    "linux-x64-flatpak":     { "name": "OmnesAgent-v0.9.0-x86_64.flatpak", "url": "...", "sha256": "..." },
    "server-linux-amd64":    { "name": "omnesagent-server-v0.9.0-linux-amd64.tar.gz", "url": "...", "sha256": "..." },
    "server-linux-arm64":    { "name": "omnesagent-server-v0.9.0-linux-arm64.tar.gz", "url": "...", "sha256": "..." }
  }
}
```

---

## 7. Детальные требования по модулям

### 7.1 `release-manifest` (P0)
- Скрипт генерации `latest.json` и `SHA256SUMS.txt` из каталога артефактов.
- GitHub Actions workflow `.github/workflows/release.yml`:
  - Триггер: push тега `v*` или `workflow_dispatch` (с выбором `prerelease`).
  - Матрица сборок: `windows-latest`, `macos-14` (`arm64`), `macos-13`/`macos-15-intel` (`x64`), `ubuntu-24.04` (Linux Desktop `.deb` + Flatpak + Server `amd64`).
  - Финальная джоба `publish-release`: собирает все артефакты, генерирует единый `SHA256SUMS.txt` и `latest.json`, публикует draft/release в GitHub Releases.

### 7.2 `desktop-installers` (P1)
- **Windows:** синхронизировать имена файлов в `packaging/windows/build_installer.ps1` с контрактом `latest.json`.
- **macOS (`packaging/macos/build_dmg.sh`):**
  - Встраивает `omnesagent` в `OmnesAgent.app/Contents/MacOS/bin/omnesagent` (обновляем поиск пути в `DesktopBackendManager`, если нужно).
  - Собирает `.dmg` (`hdiutil create`) с симлинком на `/Applications` и `.zip` через `ditto --norsrc --noextattr` (без `._*` AppleDouble мусора, по опыту `rscode`).
  - Опциональная подпись `codesign --deep --options runtime` и нотаризация `xcrun notarytool` при наличии env-секретов.
- **Linux `.deb` (`packaging/linux/deb/build_deb.sh`):**
  - Структура пакета: `/opt/omnesagent/` (Flutter Linux bundle + `bin/omnesagent`), симлинк `/usr/bin/omnesagent-desktop`, `/usr/share/applications/omnesagent.desktop`, `/usr/share/icons/hicolor/256x256/apps/omnesagent.png` и `scalable/apps/omnesagent.svg`.
  - `DEBIAN/control` с корректными зависимостями (`libgtk-3-0`, `liblzma5`, `libstdc++6`, `libwebkit2gtk-4.1-0 | libwebkit2gtk-4.0-37`), `postinst`/`prerm` обновляют кэш иконок и `.desktop`.
- **Linux Flatpak (`packaging/linux/flatpak/`):**
  - `org.omnesproducts.OmnesAgent.yml` (runtime `org.freedesktop.Platform//24.08`, finish-args: `--socket=wayland`, `--socket=fallback-x11`, `--share=network`, `--share=ipc`, `--filesystem=home`, `--device=dri`).
  - `org.omnesproducts.OmnesAgent.metainfo.xml` с описанием, лицензией и тегами релизов.
  - `build_flatpak.sh` собирает автономный single-file bundle `OmnesAgent-v<ver>-x86_64.flatpak` (установка одной командой `flatpak install --user OmnesAgent-v<ver>-x86_64.flatpak`).

### 7.3 `server-web-installer` (P1)
- `packaging/server/build_server_bundle.sh`: собирает `omnesagent` (release) + `frontend/web` (`flutter build web --release`), упаковывает в `omnesagent-server-v<ver>-linux-<arch>.tar.gz` вместе с `systemd` и `nginx` шаблонами и `version.txt`.
- `scripts/vps_install.sh`:
  - Режим по умолчанию `--from-release` (опционально `--version vX.Y.Z` или `latest`): скачивает `omnesagent-server-*.tar.gz` и `SHA256SUMS.txt` с GitHub Releases, проверяет `sha256sum -c`, разворачивает в `/opt/omnesagent/releases/<ver>`, переключает атомарный symlink `/opt/omnesagent/current`, настраивает `systemd` + `nginx` + SSL (Let's Encrypt).
  - Режим `--from-source` сохраняется как резервный вариант для кастомных веток.
- `scripts/omnesagent-update.sh`:
  - Поддерживает `--from-release` (по умолчанию): проверяет `latest.json`, сравнивает с текущей версией, скачивает архив + проверяет SHA-256, разворачивает в `/opt/omnesagent/releases/<ver>`, атомарно переключает symlink `current`, перезапускает `omnesagent.service`, проверяет `http://127.0.0.1:42617/health`; **при провале healthcheck автоматически откатывает symlink на предыдущий релиз!**

### 7.4 `self-update-engine` (P1)
- Новый модуль `backend/crates/omnesagent-gateway/src/api_update.rs` + роуты в `lib.rs`:
  - `GET /api/v1/system/update/check` — запрашивает `latest.json` (или GitHub API `releases/latest` как fallback), сравнивает SemVer с `env!("CARGO_PKG_VERSION")`, определяет подходящий asset под текущую ОС/архитектуру/режим (`desktop` vs `server`), возвращает `update_available`, `current_version`, `latest_version`, `notes`, `asset_name`, `asset_url`, `sha256`.
  - `POST /api/v1/system/update/apply` — требует явного `{"confirm": true}` (fail-closed!), скачивает нужный asset во временный каталог с ограничением размера, **вычисляет и сверяет SHA-256 с манифестом** (при несовпадении удаляет файл и возвращает `422`), затем:
    - в **Server/VPS** режиме: распаковывает в `releases/<ver>` и атомарно переключает / сохраняет backup;
    - в **Desktop** режиме: сохраняет проверенный установщик (`.exe` / `.dmg` / `.deb` / `.flatpak`) в папку загрузок обновлений и возвращает путь/команду запуска (для Windows `.exe` может запустить инсталлятор по запросу пользователя).
  - `POST /api/v1/system/update/rollback` — откат серверного symlink/бэкапа на предыдущую версию.
- Unit-тесты: сравнение SemVer (включая prerelease), парсинг `latest.json`, выбор asset по платформе, fail-closed отклонение битого SHA-256 и отсутствия `confirm: true`.

### 7.5 `update-ui` (P2)
- В `frontend/shared`: `UpdateInfo` DTO + методы `checkSystemUpdate()` и `applySystemUpdate()` в `GatewayHttpClient`.
- В `frontend/desktop` и `frontend/web`: подключить вкладку «Версия и обновления» (`_buildVersionSection` в `desktop_settings_dialog.dart`) к реальным эндпоинтам:
  - Текущая версия + кнопка «Проверить обновления».
  - При наличии обновления: номер версии, release notes, статус «SHA-256 проверен», кнопка «Скачать и установить» (строго по клику пользователя, без emoji, цвета `DesktopTheme.*`).

---

## 8. Testing Strategy

1. **Unit-тесты (Rust & Dart):**
   - `cargo test --offline -p omnesagent-gateway --lib -- api_update` (SemVer, platform asset selection, SHA-256 verify pass/fail, `confirm: true` gate).
   - `frontend/shared` `flutter test` (парсинг `UpdateInfo`).
2. **Синтаксическая и структурная проверка всех скриптов упаковки:**
   - PowerShell AST parser для `packaging/windows/build_installer.ps1`.
   - `bash -n` для всех `.sh` скриптов (`macos/build_dmg.sh`, `linux/deb/build_deb.sh`, `linux/flatpak/build_flatpak.sh`, `server/build_server_bundle.sh`, `scripts/vps_install.sh`, `scripts/omnesagent-update.sh`).
   - Валидация YAML/XML (`.github/workflows/release.yml`, Flatpak manifest + AppStream XML).
3. **CI dry-run:** прогон workflow `.github/workflows/release.yml` через `workflow_dispatch` (draft prerelease) перед первым публичным тегом.

---

## 9. Boundaries

- **Always:**
  - Проверять SHA-256 каждого скачанного артефакта fail-closed до запуска или распаковки.
  - Сохранять пользовательские данные (`~/.omnesagent`, `/var/lib/omnesagent`) при обновлении и удалении.
  - Прогонять `bash -n`, PowerShell AST check, `cargo test --offline` и `dart analyze`.
- **Ask first:**
  - Изменение имени GitHub-репозитория релизов (`Pofium/omnes-agent`) или идентификатора Flatpak (`org.omnesproducts.OmnesAgent`).
  - Подключение production-ключей подписи (Authenticode / Apple Developer ID).
  - Публикация первого реального GitHub Release тега (`git tag v... && git push`).
- **Never:**
  - Не устанавливать обновления автоматически без явного подтверждения пользователя.
  - Не класть приватные ключи подписи, токены GitHub или пароли в репозиторий или скрипты.
  - Не допускать `curl | sh` без проверки контрольных сумм для релизных бинарников.

---

## 10. Success Criteria (Критерии приёмки V1)

1. В репозитории присутствуют и валидированы все 5 пайплайнов упаковки: Windows (`.exe` + `.zip`), macOS (`.dmg` + `.zip`), Linux `.deb`, Linux `.flatpak` и Server/Web (`.tar.gz`), объединены в `.github/workflows/release.yml` с генерацией `latest.json` и `SHA256SUMS.txt`.
2. `scripts/vps_install.sh` и `scripts/omnesagent-update.sh` поддерживают `--from-release` с проверкой SHA-256 и автоматическим откатом при провале healthcheck.
3. `omnesagent-gateway` реализует `GET /api/v1/system/update/check` и `POST /api/v1/system/update/apply` с fail-closed проверкой SHA-256 и 100% зелёными unit-тестами.
4. Вкладка «Версия и обновления» во Flutter Desktop и Web показывает реальный статус обновлений из GitHub Releases и позволяет скачать/применить обновление по подтверждению пользователя (0 ошибок `dart analyze`, 0 эмодзи).

---

## 11. Out of Scope (Deferred — V2)

- Публикация в официальные сторы (**Microsoft Store MSIX**, **Flathub PR**, **Homebrew Cask**, **APT PPA**).
- Дельта-патчи бинарников (`bsdiff` / `zsync`) вместо полных архивов.
- Автоматическая фоновая подгрузка обновлений без участия пользователя.

---

## 12. Open Questions (Вопросы на согласование перед стартом реализации)

1. **Репозиторий GitHub Releases:** подтверждаете `Pofium/omnes-agent` (как в `scripts/vps_install.sh`) или другой?
2. **Flatpak App ID:** `org.omnesproducts.OmnesAgent` подходит?
3. **Ветка:** реализуем прямо на `feat/omnes-roadmap-v1` или создадим новую ветку `feat/packaging-updates-v1` от неё?
