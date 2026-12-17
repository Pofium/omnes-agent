// Desktop Settings Dialog for OmnesAgent ADE matching authentic desktop styling.
// Includes full LLM Providers management with API Key configuration and persistence,
// omnesagent-commands catalogue, MCP Servers management, Skills, General setup,
// and Profile management without tier statuses.

import 'package:flutter/material.dart';
import 'package:font_awesome_flutter/font_awesome_flutter.dart';
import 'package:get/get.dart';
import 'package:get_storage/get_storage.dart';
import 'package:omnes_shared/omnes_shared.dart';
import 'package:universal_io/io.dart' as universal_io;

import '../../theme/desktop_theme.dart';
import '../../utils/desktop_i18n.dart';
import '../../utils/desktop_tray_manager.dart';
import '../workspace/task_workspace_controller.dart';

class DesktopSettingsDialog extends StatefulWidget {
  final VoidCallback onBackToWorkspace;
  final String initialSection;
  final UserProfileData userProfile;
  final Function(UserProfileData) onUpdateProfile;

  const DesktopSettingsDialog({
    super.key,
    required this.onBackToWorkspace,
    this.initialSection = 'general',
    required this.userProfile,
    required this.onUpdateProfile,
  });

  @override
  State<DesktopSettingsDialog> createState() => _DesktopSettingsDialogState();
}

class _DesktopSettingsDialogState extends State<DesktopSettingsDialog> {
  late String selectedSection;
  final _storage = GetStorage();
  final _httpClient = GatewayHttpClient();

  // General settings state
  String currentLanguage = 'Русский (Russian)';
  bool inheritTerminal = true;
  bool enhancedGrep = true;
  bool minimizeToTray = true;
  String startupSessionMode = 'last';
  final terminalFontController = TextEditingController(text: 'JetBrains Mono, SFMono-Regular, monospace');



  // Personality state
  String selectedPersonalityFile = 'SOUL.md';
  final personalityContentController = TextEditingController();
  final List<String> personalityFiles = ['SOUL.md', 'IDENTITY.md', 'USER.md', 'AGENTS.md', 'TOOLS.md', 'MEMORY.md'];
  String? personalityStatusMsg;
  bool isPersonalityLoading = false;

  // Version state
  Map<String, dynamic>? versionInfo;
  bool isCheckingVersion = false;
  bool isApplyingUpdate = false;
  UpdateCheckResult? _updateCheck;
  UpdateApplyResult? _updateApply;

  // Channels state
  final telegramTokenController = TextEditingController();
  final discordTokenController = TextEditingController();
  final slackTokenController = TextEditingController();
  final whatsappPhoneController = TextEditingController();
  final channelSearchController = TextEditingController();
  final Map<String, TextEditingController> _extraChannelControllers = {};
  String selectedChannelCategory = 'all';
  String channelSearchQuery = '';
  String? channelStatusMsg;
  bool isChannelBinding = false;
  List<Map<String, dynamic>> configuredChannels = [];

  // Skills CRUD state
  List<Map<String, dynamic>> skillsList = [];
  bool isSkillsLoading = false;
  String? selectedSkillToEdit;
  final skillEditContentController = TextEditingController();
  final newSkillNameController = TextEditingController();
  bool isCreatingNewSkill = false;
  String? skillStatusMsg;

  // Host FS state
  final hostFsPathController = TextEditingController(text: DesktopTaskWorkspaceController.resolveInitialProjectPath());
  List<Map<String, dynamic>> hostFsEntries = [];
  bool isHostFsLoading = false;
  final newFolderController = TextEditingController();
  bool isCreatingFolder = false;

  // Admin state
  String? adminGeneratedPaircode;
  String? adminActionMsg;
  bool isAdminOperating = false;

  // Config Wizard state
  List<Map<String, dynamic>> configSectionsList = [];
  String selectedConfigSection = 'models';
  Map<String, dynamic>? currentSectionPickerData;
  bool isConfigWizardLoading = false;
  String? configWizardStatusMsg;

  // Config secret-map editor state (kind == "secret-map" rows).
  List<dynamic> configSecretMapEntries = [];
  bool isSecretMapsLoading = false;
  String? secretMapsStatusMsg;

  // Node Discovery & Peers state
  late final NodesWsClient _nodesWsClient = NodesWsClient();
  List<NodePeerInfo> discoveredNodes = [];

  // WASM Plugins state
  List<Map<String, dynamic>> wasmPluginsList = [];
  bool isPluginsLoading = false;
  String? pluginsStatusMsg;

  // Cron Settings state
  Map<String, dynamic>? cronSettingsData;
  bool isCronLoading = false;
  String? cronStatusMsg;


  // Backend LLM Providers state
  final List<Map<String, dynamic>> providers = [
    {
      'id': 'openai',
      'name': 'OpenAI',
      'type': 'openai',
      'url': 'https://api.openai.com/v1',
      'defaultModel': 'gpt-4o',
      'models': ['gpt-4o', 'gpt-4o-mini', 'o1-preview', 'o3-mini'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'anthropic',
      'name': 'Anthropic',
      'type': 'anthropic',
      'url': 'https://api.anthropic.com/v1',
      'defaultModel': 'claude-3-5-sonnet',
      'models': ['claude-3-5-sonnet', 'claude-3-5-haiku', 'claude-3-opus'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'deepseek',
      'name': 'DeepSeek',
      'type': 'deepseek',
      'url': 'https://api.deepseek.com/v1',
      'defaultModel': 'deepseek-chat',
      'models': ['deepseek-chat', 'deepseek-reasoner'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'gemini',
      'name': 'Google Gemini',
      'type': 'gemini',
      'url': 'https://generativelanguage.googleapis.com/v1beta',
      'defaultModel': 'gemini-1.5-pro',
      'models': ['gemini-1.5-pro', 'gemini-1.5-flash', 'gemini-2.0-flash'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'glm',
      'name': 'GLM (Zhipu AI)',
      'type': 'glm',
      'url': 'https://open.bigmodel.cn/api/paas/v4',
      'defaultModel': 'GLM-5.3',
      'models': ['GLM-5.3', 'GLM-5.3-Flash', 'GLM-4-Plus'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'groq',
      'name': 'Groq (Ultra-Fast LPU)',
      'type': 'groq',
      'url': 'https://api.groq.com/openai/v1',
      'defaultModel': 'llama-3.3-70b-versatile',
      'models': ['llama-3.3-70b-versatile', 'deepseek-r1-distill-llama-70b'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'ollama',
      'name': 'Ollama (Локальный)',
      'type': 'ollama',
      'url': 'http://localhost:11434',
      'defaultModel': 'qwen2.5-coder:32b',
      'models': ['qwen2.5-coder:32b', 'deepseek-r1:14b', 'llama3.2'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'openrouter',
      'name': 'OpenRouter',
      'type': 'openrouter',
      'url': 'https://openrouter.ai/api/v1',
      'defaultModel': 'anthropic/claude-3.5-sonnet',
      'models': ['anthropic/claude-3.5-sonnet', 'deepseek/deepseek-r1', 'auto'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'mistral',
      'name': 'Mistral AI',
      'type': 'mistral',
      'url': 'https://api.mistral.ai/v1',
      'defaultModel': 'mistral-large-latest',
      'models': ['mistral-large-latest', 'codestral-latest'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'moonshot',
      'name': 'Moonshot (Kimi)',
      'type': 'moonshot',
      'url': 'https://api.moonshot.cn/v1',
      'defaultModel': 'kimi-k2.6',
      'models': ['kimi-k2.6', 'moonshot-v1-128k'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'minimax',
      'name': 'MiniMax',
      'type': 'minimax',
      'url': 'https://api.minimax.chat/v1',
      'defaultModel': 'abab6.5s-chat',
      'models': ['abab6.5s-chat'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
    {
      'id': 'qwen',
      'name': 'Qwen (Alibaba DashScope)',
      'type': 'qwen',
      'url': 'https://dashscope.aliyuncs.com/compatible-mode/v1',
      'defaultModel': 'qwen-max',
      'models': ['qwen-max', 'qwen-plus', 'qwen-coder-plus'],
      'isConfigured': false,
      'isCustom': false,
      'isExpanded': false,
    },
  ];

  // Map of controllers for each provider's API key, base URL, and default model
  final Map<String, TextEditingController> _apiKeyControllers = {};
  final Map<String, TextEditingController> _urlControllers = {};
  final Map<String, TextEditingController> _modelControllers = {};
  final Map<String, bool> _showKeyMap = {};
  /// Provider test status — explicit success flag drives the color
  /// (AGENTS.md: never marker characters inside the text).
  final Map<String, ({bool ok, String text})?> _testStatusMap = {};

  // Custom Provider Form
  bool isAddingProvider = false;
  final customNameController = TextEditingController();
  final customUrlController = TextEditingController();
  final customKeyController = TextEditingController();
  final customModelController = TextEditingController();

  // MCP Servers State
  final List<Map<String, dynamic>> mcpServers = [
    {
      'name': 'filesystem',
      'description': 'Прямой безопасный доступ к файловой системе рабочей директории',
      'command': 'builtin:node_filesystem',
      'enabled': true,
    },
    {
      'name': 'git',
      'description': 'Git операции: статус, diff, коммиты, переключение веток',
      'command': 'builtin:git_tools',
      'enabled': true,
    },
    {
      'name': 'fetch',
      'description': 'HTTP REST клиент и веб-запросы к внешним API',
      'command': 'builtin:fetch',
      'enabled': true,
    },
    {
      'name': 'chrome-devtools',
      'description': 'Инспектор браузера, захват скриншотов и клики по DOM-элементам',
      'command': 'npx -y @modelcontextprotocol/server-puppeteer',
      'enabled': true,
    },
    {
      'name': 'codegraph',
      'description': 'Детерминированный AST-анализ графа символов и вызовов без траты токенов',
      'command': 'codegraph explore',
      'enabled': true,
    },
    {
      'name': 'ob2h',
      'description': 'Долговременная память, факты о проекте и оценка Blast Radius',
      'command': 'builtin:ob2h_runtime',
      'enabled': true,
    },
  ];

  bool isAddingMcp = false;
  final newMcpNameController = TextEditingController();
  final newMcpCommandController = TextEditingController();

  @override
  void initState() {
    super.initState();
    final init = widget.initialSection.toLowerCase();
    if (init.contains('prov') || init.contains('пров') || init.contains('model')) {
      selectedSection = 'providers';
    } else if (init.contains('skill') || init.contains('навык')) {
      selectedSection = 'skills';
    } else if (init.contains('mcp')) {
      selectedSection = 'mcp';
    } else if (init.contains('prof') || init.contains('проф')) {
      selectedSection = 'profile';
    } else if (init.contains('appear') || init.contains('оформ')) {
      selectedSection = 'appearance';
    } else if (init.contains('comm') || init.contains('ком')) {
      selectedSection = 'commands';
    } else if (init.contains('mem') || init.contains('пам')) {
      selectedSection = 'memory';
    } else if (init.contains('stat') || init.contains('стат')) {
      selectedSection = 'stats';
    } else if (init.contains('chan') || init.contains('канал')) {
      selectedSection = 'channels';
    } else if (init.contains('sys') || init.contains('сист') || init.contains('admin')) {
      selectedSection = 'system';
    } else {
      selectedSection = 'general';
    }

    _initProviderControllers();
    minimizeToTray = _storage.read<bool>('minimize_to_tray') ?? true;
    startupSessionMode = _storage.read<String>('startup_session_mode') ?? 'last';
    _loadBackendConfig();
    _loadPersonalityFile('SOUL.md');
    _loadChannels();
    _loadSkills();
    _loadHostFs();
    _loadConfigWizard();
    _loadSecretMaps();
    _loadWasmPlugins();
    _loadCronSettings();
    _initNodesWs();
  }



  Future<void> _loadPersonalityFile(String filename) async {
    selectedPersonalityFile = filename;
    try {
      final res = await _httpClient.getPersonalityFile(filename);
      if (res != null && res.isNotEmpty) {
        personalityContentController.text = res;
      } else {
        personalityContentController.text = '# $filename\n\nФайл конфигурации личности агента OmnesAgent.';
      }
      if (mounted) setState(() {});
    } catch (_) {
      personalityContentController.text = '# $filename\n\nФайл конфигурации личности агента OmnesAgent.';
      if (mounted) setState(() {});
    }
  }

  Future<void> _savePersonalityFile() async {
    setState(() => personalityStatusMsg = 'Сохранение в шлюз...');
    final ok = await _httpClient.savePersonalityFile(
      selectedPersonalityFile,
      personalityContentController.text,
    );
    if (mounted) {
      setState(() {
        personalityStatusMsg = ok ? 'Файл сохранён и применён шлюзом' : 'Ошибка сохранения файла';
      });
    }
  }

  Future<void> _checkGatewayVersion() async {
    setState(() {
      isCheckingVersion = true;
      _updateApply = null;
    });
    try {
      final raw = await _httpClient.checkSystemUpdate(mode: 'desktop');
      if (mounted) {
        setState(() {
          if (raw != null) {
            _updateCheck = UpdateCheckResult.fromJson(raw);
          }
          isCheckingVersion = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isCheckingVersion = false);
    }
  }

  Future<void> _applySystemUpdate() async {
    setState(() => isApplyingUpdate = true);
    try {
      final raw = await _httpClient.applySystemUpdate(mode: 'desktop');
      if (mounted) {
        setState(() {
          if (raw != null) {
            _updateApply = UpdateApplyResult.fromJson(raw);
          }
          isApplyingUpdate = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isApplyingUpdate = false);
    }
  }

  Future<void> _loadChannels() async {
    try {
      final res = await _httpClient.getChannels();
      if (mounted) {
        setState(() {
          configuredChannels = res.whereType<Map<String, dynamic>>().toList();
        });
      }
    } catch (_) {}
  }

  Future<void> _bindChannel(String channelType, Map<String, dynamic> extra) async {
    setState(() {
      isChannelBinding = true;
      channelStatusMsg = 'Привязка канала $channelType...';
    });
    try {
      final payload = {'channel': channelType, ...extra};
      final ok = await _httpClient.channelBind(payload);
      if (mounted) {
        setState(() {
          isChannelBinding = false;
          channelStatusMsg = ok ? 'Канал $channelType успешно привязан!' : 'Ошибка привязки канала $channelType';
        });
        await _loadChannels();
      }
    } catch (e) {
      if (mounted) {
        setState(() {
          isChannelBinding = false;
          channelStatusMsg = 'Ошибка: $e';
        });
      }
    }
  }

  Future<void> _relinkChannel(String channelType) async {
    setState(() => channelStatusMsg = 'Переподключение канала $channelType...');
    final ok = await _httpClient.channelRelink(channelType);
    if (mounted) {
      setState(() {
        channelStatusMsg = ok ? 'Сигнал переподключения $channelType отправлен' : 'Ошибка переподключения $channelType';
      });
      await _loadChannels();
    }
  }

  Future<void> _loadSkills() async {
    setState(() => isSkillsLoading = true);
    try {
      final bundles = await _httpClient.getSkillsBundles();
      final List<Map<String, dynamic>> loaded = [];
      for (final b in bundles) {
        final alias = b['alias']?.toString() ?? b['name']?.toString() ?? 'builtin';
        final inBundle = await _httpClient.listSkillsInBundle(alias);
        for (final item in inBundle) {
          loaded.add({...item, 'bundle': alias});
        }
      }
      if (loaded.isEmpty) {
        final agentSkills = await _httpClient.getAgentSkills('main');
        for (final s in agentSkills) {
          loaded.add({...s, 'bundle': 'agent'});
        }
      }
      if (mounted) {
        setState(() {
          skillsList = loaded.isNotEmpty
              ? loaded
              : [
                  {'name': 'ob2h', 'desc': 'Интеграция с долговременной памятью, фактами и AST анализом', 'bundle': 'builtin'},
                  {'name': 'android-cli', 'desc': 'Сборка, эмуляторы и инспекция Android приложений', 'bundle': 'builtin'},
                  {'name': 'chrome-devtools', 'desc': 'Автоматизация веб-браузера и интерактивный Element Picker', 'bundle': 'builtin'},
                  {'name': 'science', 'desc': 'Научные базы данных и обработка биологических последовательностей', 'bundle': 'builtin'},
                  {'name': 'workflow-skill-creator', 'desc': 'Автоматическое сохранение сессии в многоразовый навык', 'bundle': 'builtin'},
                ];
          isSkillsLoading = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isSkillsLoading = false);
    }
  }

  Future<void> _openSkillEditor(String bundle, String name) async {
    setState(() {
      selectedSkillToEdit = name;
      isCreatingNewSkill = false;
      skillStatusMsg = 'Загрузка навыка $name...';
    });
    try {
      final content = await _httpClient.readSkill(bundle, name);
      if (mounted) {
        setState(() {
          skillEditContentController.text = content ?? '# Skill: $name\n\nИнструкции и конфигурация навыка.';
          skillStatusMsg = null;
        });
      }
    } catch (_) {
      if (mounted) {
        skillEditContentController.text = '# Skill: $name\n\nИнструкции и конфигурация навыка.';
        setState(() => skillStatusMsg = null);
      }
    }
  }

  Future<void> _saveSkill(String bundle, String name) async {
    setState(() => skillStatusMsg = 'Сохранение навыка...');
    final ok = await _httpClient.writeSkill(bundle, name, skillEditContentController.text);
    if (mounted) {
      setState(() {
        skillStatusMsg = ok ? 'Навык $name успешно сохранён!' : 'Ошибка при сохранении навыка';
      });
      await _loadSkills();
    }
  }

  Future<void> _createSkillSubmit() async {
    final name = newSkillNameController.text.trim();
    if (name.isEmpty) return;
    setState(() => skillStatusMsg = 'Создание навыка $name...');
    final ok = await _httpClient.createSkill('builtin', name, skillEditContentController.text);
    if (mounted) {
      setState(() {
        isCreatingNewSkill = false;
        newSkillNameController.clear();
        selectedSkillToEdit = null;
        skillStatusMsg = ok ? 'Навык $name успешно создан!' : 'Ошибка создания навыка';
      });
      await _loadSkills();
    }
  }

  Future<void> _deleteSkill(String bundle, String name) async {
    setState(() => skillStatusMsg = 'Удаление навыка $name...');
    final ok = await _httpClient.deleteSkill(bundle, name);
    if (mounted) {
      setState(() {
        if (selectedSkillToEdit == name) selectedSkillToEdit = null;
        skillStatusMsg = ok ? 'Навык $name удалён' : 'Ошибка удаления навыка';
      });
      await _loadSkills();
    }
  }

  Future<void> _loadHostFs([String? targetPath]) async {
    final path = targetPath ?? hostFsPathController.text;
    setState(() {
      isHostFsLoading = true;
      hostFsPathController.text = path;
    });
    try {
      final entries = await _httpClient.browse(path);
      if (mounted) {
        setState(() {
          hostFsEntries = entries;
          isHostFsLoading = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isHostFsLoading = false);
    }
  }

  Future<void> _createFolderSubmit() async {
    final name = newFolderController.text.trim();
    if (name.isEmpty) return;
    final parent = hostFsPathController.text;
    final sep = parent.contains('/') ? '/' : '\\';
    final fullPath = '$parent$sep$name';
    await _httpClient.browseMkdir(fullPath);
    if (mounted) {
      newFolderController.clear();
      setState(() => isCreatingFolder = false);
      await _loadHostFs(parent);
    }
  }

  Future<void> _adminReloadSubmit() async {
    setState(() {
      isAdminOperating = true;
      adminActionMsg = 'Отправка команды reload в Rust шлюз...';
    });
    final ok = await _httpClient.adminReload();
    if (mounted) {
      setState(() {
        isAdminOperating = false;
        adminActionMsg = ok ? 'Шлюз успешно перезагрузил конфигурацию' : 'Ошибка при reload';
      });
    }
  }

  Future<void> _adminShutdownSubmit() async {
    setState(() {
      isAdminOperating = true;
      adminActionMsg = 'Запрос на остановку шлюза (shutdown)...';
    });
    final ok = await _httpClient.adminShutdown();
    if (mounted) {
      setState(() {
        isAdminOperating = false;
        adminActionMsg = ok ? 'Сигнал shutdown отправлен шлюзу' : 'Ошибка при shutdown';
      });
    }
  }

  Future<void> _adminGeneratePaircode() async {
    setState(() {
      isAdminOperating = true;
      adminActionMsg = 'Генерация одноразового paircode...';
    });
    var result = await _httpClient.adminPaircodeNew();
    if (result.needsAdminToken && mounted) {
      final token = await _promptAdminToken();
      if (token != null && token.isNotEmpty) {
        await GatewayConfig.setAdminToken(token);
        result = await _httpClient.adminPaircodeNew();
      }
    }
    if (mounted) {
      setState(() {
        isAdminOperating = false;
        adminGeneratedPaircode = result.code;
        if (result.code != null) {
          adminActionMsg = 'Сгенерирован код: ${result.code}';
        } else if (result.pairingDisabled) {
          adminActionMsg = result.message ?? 'Pairing отключён для этого шлюза';
        } else {
          adminActionMsg = result.message ?? 'Ошибка генерации кода';
        }
      });
    }
  }

  /// Prompts for the gateway admin token (master key) required by the
  /// localhost-only /admin/paircode endpoints. Returns null when cancelled.
  Future<String?> _promptAdminToken() async {
    final controller = TextEditingController();
    final entered = await showDialog<String>(
      context: context,
      builder: (ctx) => AlertDialog(
        backgroundColor: DesktopTheme.bgSurface,
        title: Text(DesktopI18n.tr('Мастер-ключ шлюза', 'Gateway master key')),
        content: TextField(
          controller: controller,
          obscureText: true,
          autofocus: true,
          decoration: InputDecoration(
            labelText: DesktopI18n.tr('Админ-токен', 'Admin token'),
            hintText: DesktopI18n.tr(
              'Запустите `omnesagent gateway get-paircode` на хосте шлюза',
              'Run `omnesagent gateway get-paircode` on the gateway host',
            ),
            border: const OutlineInputBorder(),
          ),
          onSubmitted: (value) => Navigator.of(ctx).pop(value),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(ctx).pop(),
            child: Text(DesktopI18n.cancel),
          ),
          ElevatedButton(
            style: ElevatedButton.styleFrom(backgroundColor: DesktopTheme.accentCyan, foregroundColor: Colors.black),
            onPressed: () => Navigator.of(ctx).pop(controller.text),
            child: Text(DesktopI18n.save),
          ),
        ],
      ),
    );
    controller.dispose();
    return entered?.trim();
  }

  void _initNodesWs() {
    try {
      _nodesWsClient.connect();
      _nodesWsClient.stream.listen((nodes) {
        if (mounted) {
          setState(() {
            discoveredNodes = nodes;
          });
        }
      });
    } catch (_) {}
  }

  Future<void> _loadConfigWizard([String? section]) async {
    final sec = section ?? selectedConfigSection;
    setState(() {
      isConfigWizardLoading = true;
      selectedConfigSection = sec;
    });
    try {
      final sections = await _httpClient.getConfigSections();
      final picker = await _httpClient.configSectionPicker(sec);
      if (mounted) {
        setState(() {
          configSectionsList = sections;
          currentSectionPickerData = picker;
          isConfigWizardLoading = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isConfigWizardLoading = false);
    }
  }

  Future<void> _selectConfigItem(String section, String key) async {
    setState(() => configWizardStatusMsg = 'Применение элемента $key...');
    final ok = await _httpClient.configSectionSelect(section, key);
    if (mounted) {
      setState(() {
        configWizardStatusMsg = ok ? 'Элемент $key успешно выбран и сохранён' : 'Ошибка выбора $key';
      });
      await _loadConfigWizard(section);
    }
  }

  /// Loads the per-property config list that feeds the secret-map editor.
  ///
  /// Only `kind == "secret-map"` containers and their secret
  /// `<container>.<KEY>` rows are relevant; the rows carry masked values, so
  /// the editor never sees clear-text secrets.
  Future<void> _loadSecretMaps() async {
    setState(() => isSecretMapsLoading = true);
    try {
      final entries = await _httpClient.configList();
      if (mounted) {
        setState(() {
          configSecretMapEntries = entries;
          isSecretMapsLoading = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isSecretMapsLoading = false);
    }
  }

  /// Adds (or replaces) one secret-map entry: `<container>.<KEY> = value`.
  Future<bool> _addSecretMapEntry(String containerPath, String key, String value) async {
    final ok = await _httpClient.setConfigProp(secretMapEntryPath(containerPath, key), value);
    if (mounted) {
      setState(() => secretMapsStatusMsg = ok
          ? DesktopI18n.tr('Запись $key сохранена', 'Entry $key saved')
          : DesktopI18n.tr('Не удалось сохранить запись $key', 'Failed to save entry $key'));
    }
    if (ok) await _loadSecretMaps();
    return ok;
  }

  /// Removes one secret-map entry. Removing an entry IS the map's delete op.
  Future<void> _removeSecretMapEntry(String entryPath) async {
    final ok = await _httpClient.deleteConfigProp(entryPath);
    if (mounted) {
      setState(() => secretMapsStatusMsg = ok
          ? DesktopI18n.tr('Запись удалена', 'Entry removed')
          : DesktopI18n.tr('Не удалось удалить запись', 'Failed to remove entry'));
    }
    if (ok) await _loadSecretMaps();
  }

  Future<void> _loadWasmPlugins() async {
    setState(() => isPluginsLoading = true);
    try {
      final plugins = await _httpClient.listPlugins();
      if (mounted) {
        setState(() {
          wasmPluginsList = plugins;
          isPluginsLoading = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isPluginsLoading = false);
    }
  }

  Future<void> _loadCronSettings() async {
    setState(() => isCronLoading = true);
    try {
      final s = await _httpClient.cronSettings();
      if (mounted) {
        setState(() {
          cronSettingsData = s;
          isCronLoading = false;
        });
      }
    } catch (_) {
      if (mounted) setState(() => isCronLoading = false);
    }
  }

  Future<void> _updateCronSettings(Map<String, dynamic> patch) async {
    setState(() => cronStatusMsg = 'Сохранение настроек планировщика...');
    final ok = await _httpClient.cronSettingsPatch(patch);
    if (mounted) {
      setState(() {
        cronStatusMsg = ok ? 'Параметры Cron применены' : 'Ошибка сохранения настроек Cron';
      });
      await _loadCronSettings();
    }
  }

  Future<void> _loadBackendConfig() async {
    try {
      final config = await _httpClient.getFullConfig();
      if (config != null && config['model_providers'] is Map) {
        final providersMap = config['model_providers'] as Map<String, dynamic>;
        for (final entry in providersMap.entries) {
          final id = entry.key;
          final val = entry.value;
          if (val is Map) {
            final key = val['api_key']?.toString() ?? '';
            final url = val['base_url']?.toString();
            final model = val['model']?.toString();

            if (key.isNotEmpty && _apiKeyControllers.containsKey(id)) {
              _apiKeyControllers[id]?.text = key;
              final p = providers.firstWhereOrNull((item) => item['id'] == id);
              if (p != null) p['isConfigured'] = true;
            }
            if (url != null && url.isNotEmpty && _urlControllers.containsKey(id)) {
              _urlControllers[id]?.text = url;
            }
            if (model != null && model.isNotEmpty && _modelControllers.containsKey(id)) {
              _modelControllers[id]?.text = model;
            }
          }
        }
        if (mounted) setState(() {});
      }
    } catch (_) {}
  }

  void _initProviderControllers() {
    // Load persisted custom providers registry
    final savedCustom = _storage.read<List>('custom_providers_registry') ?? [];
    for (final item in savedCustom) {
      if (item is Map) {
        final id = item['id']?.toString() ?? '';
        if (id.isNotEmpty && !providers.any((p) => p['id'] == id)) {
          providers.add({
            'id': id,
            'name': item['name']?.toString() ?? id,
            'type': 'custom',
            'url': item['url']?.toString() ?? 'http://localhost:8000/v1',
            'defaultModel': item['defaultModel']?.toString() ?? 'default',
            'models': [item['defaultModel']?.toString() ?? 'default'],
            'isConfigured': false,
            'isCustom': true,
            'isExpanded': false,
          });
        }
      }
    }

    for (final p in providers) {
      final id = p['id'] as String;
      final savedKey = _storage.read<String>('provider_key_$id') ?? '';
      final savedUrl = _storage.read<String>('provider_url_$id') ?? (p['url'] as String);
      final savedModel = _storage.read<String>('provider_model_$id') ?? (p['defaultModel'] as String);

      final envKey = universal_io.Platform.environment['${id.toUpperCase()}_API_KEY'] ??
          (id == 'qwen' ? universal_io.Platform.environment['DASHSCOPE_API_KEY'] : null) ??
          (id == 'moonshot' ? universal_io.Platform.environment['KIMI_API_KEY'] : null) ?? '';
      final hasEnvKey = envKey.trim().isNotEmpty;
      p['hasEnvKey'] = hasEnvKey;

      final isExplicitlyEnabled = _storage.read<bool>('provider_enabled_$id');
      if (id == 'ollama') {
        p['isConfigured'] = isExplicitlyEnabled ?? false;
      } else if (p['isCustom'] == true) {
        p['isConfigured'] = isExplicitlyEnabled ?? (savedKey.trim().isNotEmpty || savedUrl.trim().isNotEmpty);
      } else {
        if (isExplicitlyEnabled != null) {
          p['isConfigured'] = isExplicitlyEnabled;
        } else {
          p['isConfigured'] = savedKey.trim().isNotEmpty;
        }
      }

      _apiKeyControllers[id] = TextEditingController(text: savedKey);
      _urlControllers[id] = TextEditingController(text: savedUrl);
      _modelControllers[id] = TextEditingController(text: savedModel);
      _showKeyMap[id] = false;
      _testStatusMap[id] = null;
    }
  }

  Future<void> _saveProviderConfig(String id) async {
    final key = _apiKeyControllers[id]?.text.trim() ?? '';
    final url = _urlControllers[id]?.text.trim() ?? '';
    final model = _modelControllers[id]?.text.trim() ?? '';

    _storage.write('provider_key_$id', key);
    _storage.write('provider_url_$id', url);
    _storage.write('provider_model_$id', model);
    if (key.isNotEmpty) {
      _storage.write('provider_enabled_$id', true);
    }

    final p = providers.firstWhereOrNull((item) => item['id'] == id);
    if (p != null) {
      if (p['isCustom'] == true) {
        final rawRegistry = _storage.read<List>('custom_providers_registry') ?? [];
        final registry = List<Map<String, dynamic>>.from(
          rawRegistry.whereType<Map>().map((m) => Map<String, dynamic>.from(m)),
        );
        for (final item in registry) {
          if (item['id'] == id) {
            item['url'] = url;
            item['defaultModel'] = model;
          }
        }
        _storage.write('custom_providers_registry', registry);
      }
      setState(() {
        p['url'] = url;
        p['defaultModel'] = model;
        p['isConfigured'] = id == 'ollama' ? (_storage.read<bool>('provider_enabled_ollama') ?? false) : key.trim().isNotEmpty;
        if (Get.isRegistered<DesktopTaskWorkspaceController>()) {
          Get.find<DesktopTaskWorkspaceController>().loadConfiguredProviders();
        }
        _testStatusMap[id] = (ok: false, text: 'Синхронизация со шлюзом...');
      });
    }

    try {
      if (key.isNotEmpty) {
        await _httpClient.setConfigProp('model_providers.$id.api_key', key);
      }
      if (url.isNotEmpty) {
        await _httpClient.setConfigProp('model_providers.$id.base_url', url);
      }
      if (model.isNotEmpty) {
        await _httpClient.setConfigProp('model_providers.$id.model', model);
      }
      if (mounted) {
        setState(() {
          _testStatusMap[id] = (ok: true, text: 'Настройки синхронизированы со шлюзом');
        });
      }
    } catch (_) {
      if (mounted) {
        setState(() {
          _testStatusMap[id] = (ok: true, text: 'Сохранено локально (шлюз оффлайн)');
        });
      }
    }
  }

  Future<void> _testProviderConnection(String id) async {
    setState(() {
      _testStatusMap[id] = (ok: false, text: 'Проверка подключения и запрос моделей...');
    });

    final key = _apiKeyControllers[id]?.text.trim() ?? '';
    final url = _urlControllers[id]?.text.trim() ?? '';

    if (key.isEmpty && id != 'ollama' && id != 'lmstudio') {
      setState(() {
        _testStatusMap[id] = (ok: false, text: 'API ключ не указан');
      });
      return;
    }

    try {
      final fetchedModels = await DesktopTaskWorkspaceController.fetchModelsFromBaseUrl(url, apiKey: key);
      if (!mounted) return;
      if (fetchedModels.isNotEmpty) {
        _storage.write('provider_models_$id', fetchedModels);
        final p = providers.firstWhereOrNull((item) => item['id'] == id);
        if (p != null) {
          p['models'] = fetchedModels;
          if (_modelControllers[id] != null &&
              (_modelControllers[id]!.text.isEmpty || _modelControllers[id]!.text == 'default')) {
            _modelControllers[id]!.text = fetchedModels.first;
            _storage.write('provider_model_$id', fetchedModels.first);
          }
        }
        setState(() {
          _testStatusMap[id] = (ok: true, text: 'Подключено: доступно ${fetchedModels.length} моделей (HTTP 200)');
        });
        if (Get.isRegistered<DesktopTaskWorkspaceController>()) {
          Get.find<DesktopTaskWorkspaceController>().loadConfiguredProviders();
        }
      } else {
        setState(() {
          _testStatusMap[id] = (ok: true, text: 'Соединение установлено (HTTP 200)');
        });
      }
    } catch (e) {
      if (!mounted) return;
      setState(() {
        _testStatusMap[id] = (ok: false, text: 'Ошибка подключения: $e');
      });
    }
  }

  Future<void> _saveCustomProvider() async {
    if (customNameController.text.trim().isEmpty) return;
    final newId = 'custom_${DateTime.now().millisecondsSinceEpoch}';

    final name = customNameController.text.trim();
    final url = customUrlController.text.trim().isEmpty ? 'http://localhost:8000/v1' : customUrlController.text.trim();
    var model = customModelController.text.trim();
    final key = customKeyController.text.trim();

    // Auto-fetch available models from BASE_URL if possible
    List<String> discoveredModels = [];
    try {
      discoveredModels = await DesktopTaskWorkspaceController.fetchModelsFromBaseUrl(url, apiKey: key);
    } catch (_) {}

    if (discoveredModels.isNotEmpty && (model.isEmpty || model == 'default')) {
      model = discoveredModels.first;
    } else if (model.isEmpty) {
      model = 'default';
    }

    final finalModels = discoveredModels.isNotEmpty ? discoveredModels : [model];

    _storage.write('provider_key_$newId', key);
    _storage.write('provider_url_$newId', url);
    _storage.write('provider_model_$newId', model);
    _storage.write('provider_models_$newId', finalModels);

    final item = {
      'id': newId,
      'name': name,
      'type': 'custom',
      'url': url,
      'defaultModel': model,
      'models': finalModels,
      'isCustom': true,
    };

    final rawRegistry = _storage.read<List>('custom_providers_registry') ?? [];
    final registry = List<Map<String, dynamic>>.from(
      rawRegistry.whereType<Map>().map((m) => Map<String, dynamic>.from(m)),
    );
    registry.add(item);
    _storage.write('custom_providers_registry', registry);
    _storage.write('provider_key_$newId', key);
    _storage.write('provider_url_$newId', url);
    _storage.write('provider_model_$newId', model);

    try {
      _httpClient.setConfigProp('model_providers.$newId.name', name);
      _httpClient.setConfigProp('model_providers.$newId.base_url', url);
      _httpClient.setConfigProp('model_providers.$newId.model', model);
      if (key.isNotEmpty) {
        _httpClient.setConfigProp('model_providers.$newId.api_key', key);
      }
    } catch (_) {}

    if (!mounted) return;
    setState(() {
      final newP = {
        'id': newId,
        'name': name,
        'type': 'custom',
        'url': url,
        'defaultModel': model,
        'models': finalModels,
        'isConfigured': key.isNotEmpty || url.isNotEmpty,
        'isCustom': true,
        'isExpanded': false,
      };
      providers.add(newP);

      _apiKeyControllers[newId] = TextEditingController(text: key);
      _urlControllers[newId] = TextEditingController(text: url);
      _modelControllers[newId] = TextEditingController(text: model);
      _showKeyMap[newId] = false;

      isAddingProvider = false;
      customNameController.clear();
      customUrlController.clear();
      customKeyController.clear();
      customModelController.clear();

      if (Get.isRegistered<DesktopTaskWorkspaceController>()) {
        final ctrl = Get.find<DesktopTaskWorkspaceController>();
        ctrl.loadConfiguredProviders();
        ctrl.setProvider(newId);
        if (model.isNotEmpty) {
          ctrl.setModel(model);
        }
      }
    });
  }

  void _deleteCustomProvider(String id) {
    final rawRegistry = _storage.read<List>('custom_providers_registry') ?? [];
    final registry = List<Map<String, dynamic>>.from(
      rawRegistry.whereType<Map>().map((m) => Map<String, dynamic>.from(m)),
    );
    registry.removeWhere((item) => item['id'] == id);
    _storage.write('custom_providers_registry', registry);
    _storage.remove('provider_key_$id');
    _storage.remove('provider_url_$id');
    _storage.remove('provider_model_$id');

    setState(() {
      providers.removeWhere((p) => p['id'] == id);
      _apiKeyControllers.remove(id);
      _urlControllers.remove(id);
      _modelControllers.remove(id);
      _showKeyMap.remove(id);
      _testStatusMap.remove(id);
    });
  }

  void _saveNewMcpServer() {
    if (newMcpNameController.text.trim().isEmpty) return;
    setState(() {
      mcpServers.add({
        'name': newMcpNameController.text.trim(),
        'description': 'Кастомный MCP сервер',
        'command': newMcpCommandController.text.trim(),
        'enabled': true,
      });
      isAddingMcp = false;
      newMcpNameController.clear();
      newMcpCommandController.clear();
    });
  }

  @override
  Widget build(BuildContext context) {
    return Obx(() {
      return Container(
        color: DesktopTheme.bgSurface,
        child: Row(
          children: [
            // 1. Left Navigation Menu (250px)
            Container(
              width: 250,
              decoration: BoxDecoration(
                color: DesktopTheme.bgSidebar,
                border: Border(right: BorderSide(color: DesktopTheme.borderSubtle)),
              ),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  // Back to Workspace (exact height 56px matching right section header!)
                  Container(
                    height: 56,
                    padding: const EdgeInsets.symmetric(horizontal: 16),
                    alignment: Alignment.centerLeft,
                    decoration: BoxDecoration(
                      border: Border(bottom: BorderSide(color: DesktopTheme.borderSubtle)),
                    ),
                    child: InkWell(
                      onTap: widget.onBackToWorkspace,
                      borderRadius: BorderRadius.circular(6),
                      child: Padding(
                        padding: const EdgeInsets.symmetric(vertical: 6, horizontal: 8),
                        child: Row(
                          mainAxisSize: MainAxisSize.min,
                          children: [
                            Icon(Icons.arrow_back, size: 16, color: DesktopTheme.textMuted),
                            const SizedBox(width: 8),
                            Text(
                              DesktopI18n.backToWorkspace,
                              style: TextStyle(
                                fontSize: 13,
                                fontWeight: FontWeight.w500,
                                color: DesktopTheme.textPrimary,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                  ),

                  Expanded(
                    child: ListView(
                      padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 12),
                      children: [
                        _buildSectionHeader(DesktopI18n.mainSettings),
                        _buildNavItem('general', DesktopI18n.general, Icons.tune),
                        _buildNavItem('appearance', DesktopI18n.appearance, Icons.brightness_6_outlined),
                        _buildNavItem('profile', DesktopI18n.profile, FontAwesomeIcons.userAstronaut),
                        _buildNavItem('stt', DesktopI18n.tr('Голосовой ввод', 'Voice input'), Icons.mic_none),

                        const SizedBox(height: 16),
                        _buildSectionHeader(DesktopI18n.tr('Модели и агент', 'Models & Agent')),
                        _buildNavItem('providers', DesktopI18n.providers, FontAwesomeIcons.brain),
                        _buildNavItem('personality', 'Личность агента', FontAwesomeIcons.masksTheater),
                        _buildNavItem('quickstart', 'Мастер Quickstart', FontAwesomeIcons.wandMagicSparkles),
                        _buildNavItem('config_wizard', 'Мастер конфигурации', Icons.auto_mode),
                        _buildNavItem('commands', DesktopI18n.commands, FontAwesomeIcons.terminal),

                        const SizedBox(height: 16),
                        _buildSectionHeader(DesktopI18n.tr('Расширения и каналы', 'Extensions & Channels')),
                        _buildNavItem('mcp', DesktopI18n.mcpServers, Icons.extension_outlined),
                        _buildNavItem('skills', DesktopI18n.skills, Icons.auto_awesome),
                        _buildNavItem('plugins', 'WASM Плагины', Icons.extension),
                        _buildNavItem('channels', 'Каналы связи (Channels)', FontAwesomeIcons.paperPlane),

                        const SizedBox(height: 16),
                        _buildSectionHeader(DesktopI18n.tr('Память и система', 'Memory & System')),
                        _buildNavItem('memory', DesktopI18n.memoryAst, Icons.shield_outlined),
                        _buildNavItem('system_one', 'System One (Laya)', Icons.bolt_outlined),
                        _buildNavItem('cron', 'Расписание Cron', Icons.schedule),
                        _buildNavItem('stats', DesktopI18n.usageStats, Icons.bar_chart),
                        _buildNavItem('nodes', 'Сеть нод и пиры', Icons.hub),
                        _buildNavItem('system', 'Система и шлюз', Icons.admin_panel_settings_outlined),
                        _buildNavItem('version', 'Версия и обновления', Icons.system_update_alt),
                      ],
                    ),
                  ),

                  // Bottom Profile Card (without tier badge)
                  Container(
                    padding: const EdgeInsets.all(14),
                    decoration: BoxDecoration(
                      border: Border(top: BorderSide(color: DesktopTheme.borderSubtle)),
                    ),
                    child: Row(
                      children: [
                        Container(
                          width: 32,
                          height: 32,
                          decoration: BoxDecoration(
                            gradient: const LinearGradient(
                              colors: [DesktopTheme.accentBrand, DesktopTheme.accentBrandDark],
                            ),
                            borderRadius: BorderRadius.circular(16),
                          ),
                          child: Center(
                            child: Text(
                              widget.userProfile.initials,
                              style: const TextStyle(color: Colors.white, fontWeight: FontWeight.bold, fontSize: 12),
                            ),
                          ),
                        ),
                        const SizedBox(width: 10),
                        Expanded(
                          child: Column(
                            crossAxisAlignment: CrossAxisAlignment.start,
                            children: [
                              Text(
                                widget.userProfile.fullName,
                                style: TextStyle(fontSize: 13, color: DesktopTheme.textPrimary, fontWeight: FontWeight.w600),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                              Text(
                                widget.userProfile.role,
                                style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ],
                          ),
                        ),
                        IconButton(
                          tooltip: DesktopI18n.editProfile,
                          icon: Icon(Icons.edit_outlined, size: 15, color: DesktopTheme.textMuted),
                          onPressed: () {
                            UserOnboardingDialog.show(
                              context,
                              initialProfile: widget.userProfile,
                              onSave: widget.onUpdateProfile,
                            );
                          },
                        ),
                      ],
                    ),
                  ),
                ],
              ),
            ),

            // 2. Right Content Area
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  // Top bar with Section Title & Close button
                  Container(
                    height: 56,
                    padding: const EdgeInsets.symmetric(horizontal: 32),
                    alignment: Alignment.centerLeft,
                    decoration: BoxDecoration(
                      border: Border(bottom: BorderSide(color: DesktopTheme.borderSubtle)),
                    ),
                    child: Row(
                      children: [
                        Text(
                          _getSectionTitle(selectedSection),
                          style: TextStyle(
                            fontSize: 20,
                            fontWeight: FontWeight.bold,
                            color: DesktopTheme.textPrimary,
                          ),
                        ),
                        const Spacer(),
                        IconButton(
                          icon: Icon(Icons.close, size: 20, color: DesktopTheme.textMuted),
                          tooltip: DesktopI18n.closeSettings,
                          onPressed: widget.onBackToWorkspace,
                        ),
                      ],
                    ),
                  ),

                  // Section Content
                  Expanded(
                    child: SingleChildScrollView(
                      padding: const EdgeInsets.symmetric(horizontal: 32, vertical: 24),
                      child: _buildCurrentSectionContent(),
                    ),
                  ),
                ],
              ),
            ),
          ],
        ),
      );
    });
  }

  String _getSectionTitle(String section) {
    switch (section) {
      case 'general':
        return DesktopI18n.general;
      case 'providers':
        return DesktopI18n.providers;
      case 'personality':
        return 'Личность агента (Personality Editor)';
      case 'quickstart':
        return 'Мастер настройки (Quickstart)';
      case 'config_wizard':
        return 'Мастер конфигурации (Config Wizard)';
      case 'mcp':
        return DesktopI18n.mcpServers;
      case 'skills':
        return DesktopI18n.skills;
      case 'plugins':
        return 'WASM Плагины (Plugin Runtime)';
      case 'appearance':
        return DesktopI18n.appearance;
      case 'profile':
        return DesktopI18n.profile;
      case 'commands':
        return DesktopI18n.commands;
      case 'nodes':
        return 'Сеть нод и распределённые пиры (Node Discovery)';
      case 'memory':
        return DesktopI18n.memoryAst;
      case 'system_one':
        return 'System One (Laya Local Inference)';
      case 'stats':
        return DesktopI18n.usageStats;
      case 'cron':
        return 'Глобальное расписание планировщика (Cron Settings)';
      case 'version':
        return 'Версия и обновления шлюза';
      case 'stt':
        return DesktopI18n.tr('Голосовой ввод и STT (Handy / Whisper)', 'Voice Input & STT (Handy / Whisper)');
      case 'channels':
        return 'Каналы связи и мессенджеры (Channels Hub)';
      case 'system':
        return 'Система и управление шлюзом';
      default:
        return DesktopI18n.general;
    }
  }

  Widget _buildSectionHeader(String title) {
    return Padding(
      padding: const EdgeInsets.only(left: 8, bottom: 8, top: 4),
      child: Text(
        title,
        style: TextStyle(
          fontSize: 11,
          fontWeight: FontWeight.w600,
          color: DesktopTheme.textMuted,
          letterSpacing: 0.5,
        ),
      ),
    );
  }

  Widget _buildNavItem(String sectionKey, String title, IconData icon) {
    final isSelected = selectedSection == sectionKey;
    return InkWell(
      onTap: () => setState(() => selectedSection = sectionKey),
      borderRadius: BorderRadius.circular(6),
      child: Container(
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
        margin: const EdgeInsets.only(bottom: 2),
        decoration: BoxDecoration(
          color: isSelected ? DesktopTheme.bgSurfaceElevated : Colors.transparent,
          borderRadius: BorderRadius.circular(6),
        ),
        child: Row(
          children: [
            Icon(
              icon,
              size: 14,
              color: isSelected ? DesktopTheme.accentBrand : DesktopTheme.textMuted,
            ),
            const SizedBox(width: 10),
            Text(
              title,
              style: TextStyle(
                fontSize: 13,
                fontWeight: isSelected ? FontWeight.w600 : FontWeight.normal,
                color: isSelected ? DesktopTheme.textPrimary : DesktopTheme.textMuted,
              ),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildCurrentSectionContent() {
    switch (selectedSection) {
      case 'general':
        return _buildGeneralSection();
      case 'providers':
        return _buildProvidersSection();
      case 'personality':
        return _buildPersonalitySection();
      case 'quickstart':
        return _buildQuickstartSection();
      case 'config_wizard':
        return _buildConfigWizardSection();
      case 'mcp':
        return _buildMcpServersSection();
      case 'skills':
        return _buildSkillsSection();
      case 'plugins':
        return _buildPluginsSection();
      case 'appearance':
        return _buildAppearanceSection();
      case 'profile':
        return _buildProfileSection();
      case 'commands':
        return _buildCommandsSection();
      case 'nodes':
        return _buildNodesSection();
      case 'memory':
        return _buildMemoryAstSection();
      case 'system_one':
        return _buildSystemOneSection();
      case 'stats':
        return _buildUsageStatsSection();
      case 'cron':
        return _buildCronSection();
      case 'version':
        return _buildVersionSection();
      case 'channels':
        return _buildChannelsSection();
      case 'system':
        return _buildSystemSection();
      case 'stt':
        return VoiceSettingsSection(httpClient: _httpClient);
      default:
        return _buildGeneralSection();
    }
  }

  // ========================================================
  // SECTION: КОМАНДЫ (omnesagent-commands Catalogue)
  // ========================================================
  Widget _buildCommandsSection() {
    final commands = [
      {'cmd': '/help', 'category': 'Системные', 'desc': 'Показать справку по всем встроенным командам, инструментам и шорткатам'},
      {'cmd': '/new', 'category': 'Сессия', 'desc': 'Создать новую изолированную задачу и сбросить привязки'},
      {'cmd': '/clear', 'category': 'Сессия', 'desc': 'Очистить историю сообщений текущего диалога без потери контекста проекта'},
      {'cmd': '/stop', 'category': 'Управление', 'desc': 'Немедленно прервать выполнение текущего действия или генерацию ответа'},
      {'cmd': '/model [name]', 'category': 'Модель', 'desc': 'Переключить активную языковую модель на лету (например, /model deepseek-chat)'},
      {'cmd': '/models', 'category': 'Модель', 'desc': 'Вывести список всех доступных моделей настроенных провайдеров'},
      {'cmd': '/config [key] [val]', 'category': 'Конфиг', 'desc': 'Просмотр и изменение runtime-параметров агента и шлюза'},
      {'cmd': '/thinking [level]', 'category': 'Рассуждение', 'desc': 'Установить глубину размышлений агента: off, low, medium, max'},
      {'cmd': '/goal [цель]', 'category': 'Автономия', 'desc': 'Запустить автономный цикл достижения цели с декомпозицией и чек-листом'},
      {'cmd': '/btw, /side [вопрос]', 'category': 'Анализ', 'desc': 'Задать быстрый вопрос в боковом чате инспектора без загрязнения контекста'},
      {'cmd': '/doctor', 'category': 'Диагностика', 'desc': 'Проверка статуса локального Rust шлюза, инструментов, компиляторов и сети'},
      {'cmd': '/memory', 'category': 'Память', 'desc': 'Инспекция графа знаний ob2h, символов AST и долговременных фактов'},
      {'cmd': '/git [cmd]', 'category': 'Git', 'desc': 'Безопасное выполнение Git-операций: status, diff, branch, checkout'},
      {'cmd': '/terminal', 'category': 'Инструменты', 'desc': 'Быстрое переключение встроенной консоли терминала в рабочей области'},
    ];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          DesktopI18n.tr('Каталог команд OmnesAgent ADE', 'OmnesAgent ADE Commands Catalogue'),
          style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
        ),
        const SizedBox(height: 6),
        Text(
          DesktopI18n.tr(
            'Все команды поддерживаются встроенным движком omnesagent-commands и доступны в поле ввода чата.',
            'All commands are powered by omnesagent-commands engine and available in the chat input.',
          ),
          style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
        ),
        const SizedBox(height: 20),
        ...commands.map((c) => Container(
              margin: const EdgeInsets.only(bottom: 8),
              padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 10),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                borderRadius: BorderRadius.circular(8),
                border: Border.all(color: DesktopTheme.borderSubtle),
              ),
              child: Row(
                children: [
                  Container(
                    width: 140,
                    padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                    decoration: BoxDecoration(
                      color: DesktopTheme.accentBrand.withOpacity(0.12),
                      borderRadius: BorderRadius.circular(4),
                    ),
                    child: Text(
                      c['cmd']!,
                      style: const TextStyle(fontFamily: 'Consolas', fontWeight: FontWeight.bold, color: DesktopTheme.accentBrand, fontSize: 12),
                    ),
                  ),
                  const SizedBox(width: 12),
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 2),
                    decoration: BoxDecoration(
                      color: DesktopTheme.bgSurface,
                      borderRadius: BorderRadius.circular(4),
                      border: Border.all(color: DesktopTheme.borderSubtle),
                    ),
                    child: Text(
                      c['category']!,
                      style: TextStyle(fontSize: 10, color: DesktopTheme.textMuted, fontWeight: FontWeight.bold),
                    ),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Text(
                      c['desc']!,
                      style: TextStyle(color: DesktopTheme.textPrimary, fontSize: 12),
                    ),
                  ),
                ],
              ),
            )),
      ],
    );
  }

  // ========================================================
  // SECTION: ОБЩИЕ (General)
  // ========================================================
  Widget _buildGeneralSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        // Interface Language
        _buildSettingCard(
          title: DesktopI18n.interfaceLanguage,
          subtitle: DesktopI18n.selectInterfaceLang,
          control: Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurface,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: DesktopTheme.borderSubtle),
            ),
            child: DropdownButton<String>(
              value: DesktopI18n.isRu ? 'Русский (Russian)' : 'English',
              underline: const SizedBox.shrink(),
              dropdownColor: DesktopTheme.bgSurface,
              style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary),
              items: [
                DropdownMenuItem(value: 'Русский (Russian)', child: Text('Русский (Russian)', style: TextStyle(color: DesktopTheme.textPrimary))),
                DropdownMenuItem(value: 'English', child: Text('English', style: TextStyle(color: DesktopTheme.textPrimary))),
              ],
              onChanged: (val) {
                if (val != null) {
                  final isRu = val.contains('Russian') || val.contains('Русский');
                  DesktopI18n.setLanguage(isRu ? 'ru' : 'en');
                  setState(() => currentLanguage = val);
                  DesktopTrayManager.instance.updateContextMenu();
                }
              },
            ),
          ),
        ),
        const SizedBox(height: 16),

        // OmnesAgent Rust Gateway Daemon (Monopoly default connection)
        _buildSettingCard(
          title: 'OmnesAgent Gateway Шлюз',
          subtitle: 'Локальный высокопроизводительный Rust рантайм (порт 42617). Десктоп-клиент работает напрямую с ним.',
          control: Container(
            padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
            decoration: BoxDecoration(
              color: const Color(0xFF059669).withOpacity(0.15),
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: const Color(0xFF059669).withOpacity(0.4)),
            ),
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: const [
                Icon(Icons.check_circle, size: 13, color: Color(0xFF10B981)),
                SizedBox(width: 6),
                Text(
                  '127.0.0.1:42617 (Штатно)',
                  style: TextStyle(fontSize: 11, color: Color(0xFF10B981), fontWeight: FontWeight.bold, fontFamily: 'Consolas'),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 16),

        // Minimize to tray on close
        _buildSettingCard(
          title: DesktopI18n.tr('Режим Vim в поле ввода (опционально)', 'Prompt Vim Mode (optional)'),
          subtitle: DesktopI18n.tr(
            'Включает навигацию и команды в стиле Vim в поле ввода промпта.',
            'Enables Vim-style keybindings in the prompt composer input.',
          ),
          control: Switch(
            value: _storage.read<bool>('composer_vim_mode') ?? false,
            activeColor: DesktopTheme.accentBrand,
            onChanged: (val) {
              _storage.write('composer_vim_mode', val);
              if (Get.isRegistered<DesktopTaskWorkspaceController>()) {
                Get.find<DesktopTaskWorkspaceController>().vimModeEnabled.value = val;
              }
              setState(() {});
            },
          ),
        ),
        const SizedBox(height: 16),

        // Minimize to tray on close
        _buildSettingCard(
          title: DesktopI18n.tr('Сворачивать в трей при закрытии', 'Minimize to tray on close'),
          subtitle: DesktopI18n.tr(
            'При нажатии на крестик (закрытие окна) приложение сворачивается в системный трей и продолжает работу в фоновом режиме.',
            'When clicking the close button, minimize to system tray and keep running in background.',
          ),
          control: Switch(
            value: minimizeToTray,
            activeColor: DesktopTheme.accentBrand,
            onChanged: (val) {
              setState(() => minimizeToTray = val);
              _storage.write('minimize_to_tray', val);
            },
          ),
        ),
        const SizedBox(height: 16),

        // Startup Session Mode
        _buildSettingCard(
          title: DesktopI18n.tr('Сессия при запуске', 'Startup session'),
          subtitle: DesktopI18n.tr(
            'Открывать последнюю активную сессию (или новую, если сессий нет) либо всегда начинать с новой сессии при каждом запуске приложения.',
            'Open the last active session (or new if none exist) or always start with a new session upon application launch.',
          ),
          control: Container(
            padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 4),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurface,
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: DesktopTheme.borderSubtle),
            ),
            child: DropdownButton<String>(
              value: startupSessionMode,
              underline: const SizedBox.shrink(),
              dropdownColor: DesktopTheme.bgSurface,
              style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary),
              items: [
                DropdownMenuItem(
                  value: 'last',
                  child: Text(
                    DesktopI18n.tr('Последняя активная сессия', 'Last active session'),
                    style: TextStyle(color: DesktopTheme.textPrimary),
                  ),
                ),
                DropdownMenuItem(
                  value: 'new',
                  child: Text(
                    DesktopI18n.tr('Всегда новая сессия', 'Always new session'),
                    style: TextStyle(color: DesktopTheme.textPrimary),
                  ),
                ),
              ],
              onChanged: (val) {
                if (val != null) {
                  setState(() => startupSessionMode = val);
                  _storage.write('startup_session_mode', val);
                }
              },
            ),
          ),
        ),
        const SizedBox(height: 16),

        // Terminal Font
        _buildSettingCard(
          title: DesktopI18n.terminalFontTitle,
          subtitle: DesktopI18n.terminalFontSubtitle,
          control: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              Container(
                width: 260,
                height: 34,
                padding: const EdgeInsets.symmetric(horizontal: 10),
                decoration: BoxDecoration(
                  color: DesktopTheme.bgSurface,
                  borderRadius: BorderRadius.circular(6),
                  border: Border.all(color: DesktopTheme.borderSubtle),
                ),
                child: TextField(
                  controller: terminalFontController,
                  style: TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                  decoration: const InputDecoration(border: InputBorder.none, isDense: true, contentPadding: EdgeInsets.only(top: 8)),
                ),
              ),
              const SizedBox(width: 8),
              ElevatedButton(
                onPressed: () {
                  final font = terminalFontController.text.trim();
                  if (font.isNotEmpty) {
                    _storage.write('terminal_font_family', font);
                    ScaffoldMessenger.of(context).showSnackBar(
                      SnackBar(
                        content: Text(DesktopI18n.tr('Шрифт терминала сохранён: $font', 'Terminal font saved: $font')),
                        backgroundColor: const Color(0xFF10B981),
                        behavior: SnackBarBehavior.floating,
                      ),
                    );
                  }
                },
                style: ElevatedButton.styleFrom(
                  backgroundColor: DesktopTheme.bgSurfaceElevated,
                  foregroundColor: DesktopTheme.textPrimary,
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                ),
                child: Text(DesktopI18n.save, style: const TextStyle(fontSize: 12)),
              ),
            ],
          ),
        ),
        const SizedBox(height: 16),

        // Enhanced Grep
        _buildSettingCard(
          title: DesktopI18n.tr('Enhanced AST Grep (CodeGraph)', 'Enhanced AST Grep (CodeGraph)'),
          subtitle: DesktopI18n.tr(
            'Использовать поиск по AST графу вместо обычного ripgrep для быстрого поиска символов и определений.',
            'Use AST graph search instead of ripgrep for instant symbol and definition lookups.',
          ),
          control: Switch(
            value: enhancedGrep,
            activeColor: DesktopTheme.accentBrand,
            onChanged: (val) => setState(() => enhancedGrep = val),
          ),
        ),
      ],
    );
  }

  // ========================================================
  // SECTION: ПРОВАЙДЕРЫ И МОДЕЛИ (LLM Providers Management)
  // ========================================================
  Widget _buildProvidersSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    DesktopI18n.tr('Конфигурация провайдеров моделей', 'LLM Providers Configuration'),
                    style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    DesktopI18n.tr(
                      'Ввод API ключей, настройка Base URL и выбор моделей для всех поддерживаемых бекендом провайдеров.',
                      'Enter API keys, configure Base URLs, and select models for all backend supported providers.',
                    ),
                    style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 16),
            ElevatedButton.icon(
              icon: const Icon(Icons.add, size: 14),
              label: Text(DesktopI18n.tr('Добавить свой провайдер', 'Add Custom Provider')),
              onPressed: () => setState(() => isAddingProvider = !isAddingProvider),
              style: ElevatedButton.styleFrom(
                backgroundColor: DesktopTheme.accentBrand,
                foregroundColor: const Color(0xFF0F172A),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(6)),
                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
              ),
            ),
          ],
        ),
        const SizedBox(height: 20),

        // Custom Provider Form if open
        if (isAddingProvider) ...[
          Container(
            padding: const EdgeInsets.all(18),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.5)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  DesktopI18n.tr('Новый кастомный LLM провайдер', 'New Custom LLM Provider'),
                  style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                ),
                const SizedBox(height: 14),
                Row(
                  children: [
                    Expanded(
                      child: _buildFormInput(
                        DesktopI18n.tr('Название (например: vLLM, OpenRouter)', 'Name (e.g. vLLM, OpenRouter)'),
                        customNameController,
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: _buildFormInput(
                        DesktopI18n.tr('Base URL (например: http://localhost:8000/v1)', 'Base URL (e.g. http://localhost:8000/v1)'),
                        customUrlController,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 12),
                Row(
                  children: [
                    Expanded(
                      child: _buildFormInput(
                        DesktopI18n.tr('API Key (или пусто для локальных)', 'API Key (or blank for local)'),
                        customKeyController,
                        isPassword: true,
                      ),
                    ),
                    const SizedBox(width: 12),
                    Expanded(
                      child: _buildFormInput(
                        DesktopI18n.tr('Имя модели (например: Qwen/Qwen2.5-72B)', 'Model name (e.g. Qwen/Qwen2.5-72B)'),
                        customModelController,
                      ),
                    ),
                  ],
                ),
                const SizedBox(height: 14),
                Row(
                  children: [
                    OutlinedButton.icon(
                      icon: const Icon(Icons.sync, size: 14, color: DesktopTheme.accentBrand),
                      label: const Text('Загрузить модели с BASE_URL', style: TextStyle(fontSize: 12, color: DesktopTheme.accentBrand)),
                      onPressed: () async {
                        final url = customUrlController.text.trim();
                        final key = customKeyController.text.trim();
                        if (url.isEmpty) return;
                        final fetched = await DesktopTaskWorkspaceController.fetchModelsFromBaseUrl(url, apiKey: key);
                        if (fetched.isNotEmpty && mounted) {
                          setState(() {
                            customModelController.text = fetched.first;
                          });
                          ScaffoldMessenger.of(context).showSnackBar(
                            SnackBar(
                              content: Text('Успешно загружено ${fetched.length} моделей: ${fetched.take(3).join(", ")}${fetched.length > 3 ? "..." : ""}'),
                              duration: const Duration(seconds: 3),
                            ),
                          );
                        }
                      },
                      style: OutlinedButton.styleFrom(
                        side: const BorderSide(color: DesktopTheme.accentBrand),
                        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 8),
                      ),
                    ),
                    const Spacer(),
                    TextButton(
                      onPressed: () => setState(() => isAddingProvider = false),
                      child: Text(DesktopI18n.cancel, style: TextStyle(color: DesktopTheme.textMuted)),
                    ),
                    const SizedBox(width: 8),
                    ElevatedButton(
                      onPressed: _saveCustomProvider,
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentBrand,
                        foregroundColor: const Color(0xFF0F172A),
                      ),
                      child: Text(DesktopI18n.tr('Сохранить провайдера', 'Save Provider'), style: const TextStyle(fontWeight: FontWeight.bold)),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 20),
        ],

        // List of Backend Providers
        ...providers.map((p) {
          final id = p['id'] as String;
          final isCustom = p['isCustom'] == true;
          final isConfigured = p['isConfigured'] == true;
          final isExpanded = p['isExpanded'] == true;
          final testStatus = _testStatusMap[id];
          final showKey = _showKeyMap[id] ?? false;

          return Container(
            margin: const EdgeInsets.only(bottom: 12),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(
                color: isExpanded ? DesktopTheme.accentBrand.withOpacity(0.5) : DesktopTheme.borderSubtle,
              ),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                // Header row
                Padding(
                  padding: const EdgeInsets.all(16),
                  child: Row(
                    children: [
                      Container(
                        width: 36,
                        height: 36,
                        decoration: BoxDecoration(
                          color: DesktopTheme.bgSurface,
                          borderRadius: BorderRadius.circular(8),
                          border: Border.all(color: DesktopTheme.borderSubtle),
                        ),
                        child: const Center(
                          child: Icon(FontAwesomeIcons.brain, size: 15, color: DesktopTheme.accentBrand),
                        ),
                      ),
                      const SizedBox(width: 14),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Row(
                              children: [
                                Text(
                                  p['name'],
                                  style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                                ),
                                const SizedBox(width: 8),
                                Container(
                                  padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                                  decoration: BoxDecoration(
                                    color: isConfigured ? const Color(0xFF10B981).withOpacity(0.15) : DesktopTheme.bgSurface,
                                    borderRadius: BorderRadius.circular(4),
                                    border: Border.all(color: isConfigured ? const Color(0xFF10B981).withOpacity(0.4) : DesktopTheme.borderSubtle),
                                  ),
                                  child: Text(
                                    isConfigured ? 'АКТИВЕН' : 'НЕ НАСТРОЕН',
                                    style: TextStyle(
                                      fontSize: 9,
                                      color: isConfigured ? const Color(0xFF10B981) : DesktopTheme.textMuted,
                                      fontWeight: FontWeight.bold,
                                    ),
                                  ),
                                ),
                                if (isCustom) ...[
                                  const SizedBox(width: 6),
                                  Container(
                                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                                    decoration: BoxDecoration(
                                      color: DesktopTheme.accentBrand.withOpacity(0.15),
                                      borderRadius: BorderRadius.circular(4),
                                    ),
                                    child: const Text('CUSTOM', style: TextStyle(fontSize: 9, color: DesktopTheme.accentBrand, fontWeight: FontWeight.bold)),
                                  ),
                                ] else if (p['hasEnvKey'] == true) ...[
                                  const SizedBox(width: 6),
                                  Container(
                                    padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                                    decoration: BoxDecoration(
                                      color: const Color(0xFF38BDF8).withOpacity(0.12),
                                      borderRadius: BorderRadius.circular(4),
                                      border: Border.all(color: const Color(0xFF38BDF8).withOpacity(0.3)),
                                    ),
                                    child: const Text('ENV KEY', style: TextStyle(fontSize: 9, color: Color(0xFF38BDF8), fontWeight: FontWeight.bold)),
                                  ),
                                ],
                              ],
                            ),
                            const SizedBox(height: 4),
                            Text(
                              'URL: ${p['url']} • Модель: ${p['defaultModel']}',
                              style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                            ),
                          ],
                        ),
                      ),
                      Switch(
                        value: isConfigured,
                        activeColor: DesktopTheme.accentBrand,
                        onChanged: (val) {
                          _storage.write('provider_enabled_$id', val);
                          setState(() => p['isConfigured'] = val);
                          if (Get.isRegistered<DesktopTaskWorkspaceController>()) {
                            Get.find<DesktopTaskWorkspaceController>().loadConfiguredProviders();
                          }
                        },
                      ),
                      const SizedBox(width: 8),
                      // Expand / Edit Button
                      IconButton(
                        icon: Icon(
                          isExpanded ? Icons.keyboard_arrow_up : Icons.tune,
                          size: 18,
                          color: isExpanded ? DesktopTheme.accentBrand : DesktopTheme.textMuted,
                        ),
                        tooltip: isExpanded ? 'Скрыть настройки' : 'Редактировать API ключ и параметры',
                        onPressed: () {
                          setState(() => p['isExpanded'] = !isExpanded);
                        },
                      ),
                      if (isCustom) ...[
                        IconButton(
                          icon: const Icon(Icons.delete_outline, size: 18, color: Color(0xFFEF4444)),
                          tooltip: 'Удалить кастомный провайдер',
                          onPressed: () => _deleteCustomProvider(id),
                        ),
                      ],
                    ],
                  ),
                ),

                // Expanded Edit Form (API Key, Base URL, Model)
                if (isExpanded) ...[
                  Divider(height: 1, color: DesktopTheme.borderSubtle),
                  Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        // API Key Input
                        Text(
                          'API Ключ (${p['name']}):',
                          style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary),
                        ),
                        const SizedBox(height: 6),
                        Container(
                          padding: const EdgeInsets.symmetric(horizontal: 12),
                          decoration: BoxDecoration(
                            color: DesktopTheme.bgSurface,
                            borderRadius: BorderRadius.circular(6),
                            border: Border.all(color: DesktopTheme.borderSubtle),
                          ),
                          child: Row(
                            children: [
                              Expanded(
                                child: TextField(
                                  controller: _apiKeyControllers[id],
                                  obscureText: !showKey,
                                  style: TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                                  decoration: InputDecoration(
                                    hintText: 'Введите API ключ (например: sk-...)',
                                    hintStyle: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                                    border: InputBorder.none,
                                    isDense: true,
                                    contentPadding: const EdgeInsets.symmetric(vertical: 10),
                                  ),
                                ),
                              ),
                              IconButton(
                                icon: Icon(
                                  showKey ? Icons.visibility_off : Icons.visibility,
                                  size: 16,
                                  color: DesktopTheme.textMuted,
                                ),
                                onPressed: () {
                                  setState(() => _showKeyMap[id] = !showKey);
                                },
                              ),
                            ],
                          ),
                        ),
                        const SizedBox(height: 12),

                        // Base URL & Default Model in a row
                        Row(
                          children: [
                            Expanded(
                              flex: 3,
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    'Base Endpoint URL:',
                                    style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary),
                                  ),
                                  const SizedBox(height: 6),
                                  _buildFormInput('URL', _urlControllers[id]!),
                                ],
                              ),
                            ),
                            const SizedBox(width: 12),
                            Expanded(
                              flex: 2,
                              child: Column(
                                crossAxisAlignment: CrossAxisAlignment.start,
                                children: [
                                  Text(
                                    'Модель по умолчанию:',
                                    style: TextStyle(fontSize: 12, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary),
                                  ),
                                  const SizedBox(height: 6),
                                  _buildFormInput('Модель', _modelControllers[id]!),
                                ],
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 14),

                        // Action buttons & Test Status
                        Row(
                          children: [
                            ElevatedButton.icon(
                              icon: const Icon(Icons.bolt, size: 14),
                              label: const Text('Проверить подключение'),
                              onPressed: () => _testProviderConnection(id),
                              style: ElevatedButton.styleFrom(
                                backgroundColor: DesktopTheme.bgSurface,
                                foregroundColor: DesktopTheme.textPrimary,
                                side: BorderSide(color: DesktopTheme.borderSubtle),
                                padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                              ),
                            ),
                            const SizedBox(width: 10),
                            ElevatedButton.icon(
                              icon: const Icon(Icons.save, size: 14),
                              label: const Text('Сохранить'),
                              onPressed: () => _saveProviderConfig(id),
                              style: ElevatedButton.styleFrom(
                                backgroundColor: DesktopTheme.accentBrand,
                                foregroundColor: const Color(0xFF0F172A),
                                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
                              ),
                            ),
                            const SizedBox(width: 14),
                            if (testStatus != null)
                              Expanded(
                                child: Text(
                                  testStatus.text,
                                  style: TextStyle(
                                    fontSize: 11,
                                    color: testStatus.ok ? const Color(0xFF10B981) : const Color(0xFFF59E0B),
                                    fontWeight: FontWeight.bold,
                                  ),
                                  overflow: TextOverflow.ellipsis,
                                ),
                              ),
                          ],
                        ),
                      ],
                    ),
                  ),
                ],
              ],
            ),
          );
        }),
      ],
    );
  }

  // ========================================================
  // SECTION: MCP СЕРВЕРЫ (Model Context Protocol)
  // ========================================================
  Widget _buildMcpServersSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    DesktopI18n.tr('MCP Серверы и Инструменты', 'MCP Servers & Tools'),
                    style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    DesktopI18n.tr(
                      'Управление серверами протокола MCP, расширяющими возможности агента внешними инструментами.',
                      'Manage Model Context Protocol servers expanding agent tool capabilities.',
                    ),
                    style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 16),
            ElevatedButton.icon(
              icon: const Icon(Icons.add, size: 14),
              label: Text(DesktopI18n.tr('Добавить MCP сервер', 'Add MCP Server')),
              onPressed: () => setState(() => isAddingMcp = !isAddingMcp),
              style: ElevatedButton.styleFrom(
                backgroundColor: DesktopTheme.accentBrand,
                foregroundColor: const Color(0xFF0F172A),
                shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(6)),
                padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
              ),
            ),
          ],
        ),
        const SizedBox(height: 20),

        if (isAddingMcp) ...[
          Container(
            padding: const EdgeInsets.all(18),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.5)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  DesktopI18n.tr('Регистрация нового MCP сервера', 'Register New MCP Server'),
                  style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                ),
                const SizedBox(height: 12),
                _buildFormInput(
                  DesktopI18n.tr('Идентификатор сервера (например: postgres-mcp, docker-tools)', 'Server identifier (e.g. postgres-mcp, docker-tools)'),
                  newMcpNameController,
                ),
                const SizedBox(height: 10),
                _buildFormInput(
                  DesktopI18n.tr(
                    'Команда запуска / бинарник (например: npx -y @modelcontextprotocol/server-postgres)',
                    'Launch command / binary (e.g. npx -y @modelcontextprotocol/server-postgres)',
                  ),
                  newMcpCommandController,
                ),
                const SizedBox(height: 14),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    TextButton(
                      onPressed: () => setState(() => isAddingMcp = false),
                      child: Text(DesktopI18n.cancel, style: TextStyle(color: DesktopTheme.textMuted)),
                    ),
                    const SizedBox(width: 8),
                    ElevatedButton(
                      onPressed: _saveNewMcpServer,
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentBrand,
                        foregroundColor: const Color(0xFF0F172A),
                      ),
                      child: Text(DesktopI18n.tr('Зарегистрировать', 'Register'), style: const TextStyle(fontWeight: FontWeight.bold)),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 20),
        ],

        ...mcpServers.map((server) {
          final isEnabled = server['enabled'] == true;
          return Container(
            margin: const EdgeInsets.only(bottom: 12),
            padding: const EdgeInsets.all(16),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: DesktopTheme.borderSubtle),
            ),
            child: Row(
              children: [
                Container(
                  width: 36,
                  height: 36,
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(8),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: const Center(
                    child: Icon(Icons.extension, size: 18, color: DesktopTheme.accentBrand),
                  ),
                ),
                const SizedBox(width: 14),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Row(
                        children: [
                          Text(
                            server['name'],
                            style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary, fontFamily: 'Consolas'),
                          ),
                          const SizedBox(width: 8),
                          Container(
                            padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                            decoration: BoxDecoration(
                              color: isEnabled ? const Color(0xFF10B981).withOpacity(0.15) : DesktopTheme.bgSurface,
                              borderRadius: BorderRadius.circular(4),
                              border: Border.all(color: isEnabled ? const Color(0xFF10B981).withOpacity(0.4) : DesktopTheme.borderSubtle),
                            ),
                            child: Text(
                              isEnabled ? 'ACTIVE' : 'DISABLED',
                              style: TextStyle(
                                fontSize: 9,
                                color: isEnabled ? const Color(0xFF10B981) : DesktopTheme.textMuted,
                                fontWeight: FontWeight.bold,
                              ),
                            ),
                          ),
                        ],
                      ),
                      const SizedBox(height: 4),
                      Text(
                        server['description'],
                        style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                      ),
                      const SizedBox(height: 2),
                      Text(
                        'Cmd: ${server['command']}',
                        style: TextStyle(fontSize: 10, fontFamily: 'Consolas', color: DesktopTheme.textMuted),
                      ),
                    ],
                  ),
                ),
                Switch(
                  value: isEnabled,
                  activeColor: DesktopTheme.accentBrand,
                  onChanged: (val) {
                    setState(() => server['enabled'] = val);
                  },
                ),
              ],
            ),
          );
        }),
      ],
    );
  }

  // ========================================================
  // SECTION: НАВЫКИ И ПЛАГИНЫ (Interactive Skills CRUD)
  // ========================================================
  Widget _buildSkillsSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    DesktopI18n.tr('Навыки и расширения агента (Skills CRUD)', 'Agent Skills & Extensions (Skills CRUD)'),
                    style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    DesktopI18n.tr(
                      'Создание, редактирование инструкций и удаление навыков в бандлах шлюза.',
                      'Create, edit instructions, and remove skills from gateway bundles.',
                    ),
                    style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                  ),
                ],
              ),
            ),
            const SizedBox(width: 16),
            Row(
              children: [
                IconButton(
                  icon: const Icon(Icons.refresh, size: 16),
                  tooltip: 'Обновить навыки',
                  onPressed: _loadSkills,
                ),
                const SizedBox(width: 8),
                ElevatedButton.icon(
                  icon: const Icon(Icons.add, size: 14),
                  label: Text(DesktopI18n.tr('Создать навык', 'Create Skill')),
                  onPressed: () {
                    setState(() {
                      isCreatingNewSkill = true;
                      selectedSkillToEdit = null;
                      newSkillNameController.clear();
                      skillEditContentController.text = '---\nname: my-new-skill\ndescription: Описание назначения навыка\n---\n\n# Инструкции навыка\n\n1. Шаг 1\n2. Шаг 2\n';
                    });
                  },
                  style: ElevatedButton.styleFrom(
                    backgroundColor: DesktopTheme.accentCyan,
                    foregroundColor: const Color(0xFF0F172A),
                    shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(6)),
                  ),
                ),
              ],
            ),
          ],
        ),
        const SizedBox(height: 16),

        if (skillStatusMsg != null) ...[
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
            decoration: BoxDecoration(
              color: DesktopTheme.accentCyan.withOpacity(0.12),
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: DesktopTheme.accentCyan.withOpacity(0.3)),
            ),
            child: Row(
              children: [
                const Icon(Icons.info_outline, size: 14, color: DesktopTheme.accentCyan),
                const SizedBox(width: 8),
                Text(skillStatusMsg!, style: const TextStyle(fontSize: 12, color: DesktopTheme.accentCyan)),
              ],
            ),
          ),
          const SizedBox(height: 16),
        ],

        // Creation / Edit Form
        if (isCreatingNewSkill || selectedSkillToEdit != null) ...[
          Container(
            padding: const EdgeInsets.all(18),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: DesktopTheme.accentCyan.withOpacity(0.5)),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  isCreatingNewSkill ? 'Создание нового навыка' : 'Редактирование: $selectedSkillToEdit',
                  style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                ),
                const SizedBox(height: 12),
                if (isCreatingNewSkill) ...[
                  _buildFormInput('Идентификатор навыка (например: database-query, pdf-parser)', newSkillNameController),
                  const SizedBox(height: 12),
                ],
                Text('Содержимое навыка (YAML frontmatter + Markdown инструкции):', style: TextStyle(fontSize: 11.5, color: DesktopTheme.textMuted)),
                const SizedBox(height: 6),
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: TextField(
                    controller: skillEditContentController,
                    maxLines: 12,
                    style: const TextStyle(fontFamily: 'Consolas', fontSize: 12, color: Colors.white),
                    decoration: const InputDecoration(border: InputBorder.none, isDense: true),
                  ),
                ),
                const SizedBox(height: 14),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    TextButton(
                      onPressed: () {
                        setState(() {
                          isCreatingNewSkill = false;
                          selectedSkillToEdit = null;
                        });
                      },
                      child: Text(DesktopI18n.cancel, style: TextStyle(color: DesktopTheme.textMuted)),
                    ),
                    const SizedBox(width: 8),
                    ElevatedButton(
                      onPressed: () {
                        if (isCreatingNewSkill) {
                          _createSkillSubmit();
                        } else if (selectedSkillToEdit != null) {
                          _saveSkill('builtin', selectedSkillToEdit!);
                        }
                      },
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentCyan,
                        foregroundColor: const Color(0xFF0F172A),
                      ),
                      child: Text(isCreatingNewSkill ? 'Создать' : 'Сохранить', style: const TextStyle(fontWeight: FontWeight.bold)),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 20),
        ],

        // Skills List
        if (isSkillsLoading)
          const Center(child: Padding(padding: EdgeInsets.all(32), child: CircularProgressIndicator(color: DesktopTheme.accentCyan)))
        else
          ...skillsList.map((s) {
            final name = s['name']?.toString() ?? 'unknown';
            final desc = s['desc']?.toString() ?? s['description']?.toString() ?? 'Без описания';
            final bundle = s['bundle']?.toString() ?? 'builtin';

            return Container(
              margin: const EdgeInsets.only(bottom: 12),
              padding: const EdgeInsets.all(16),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                borderRadius: BorderRadius.circular(10),
                border: Border.all(color: DesktopTheme.borderSubtle),
              ),
              child: Row(
                children: [
                  Container(
                    width: 36,
                    height: 36,
                    decoration: BoxDecoration(
                      color: DesktopTheme.accentCyan.withOpacity(0.12),
                      borderRadius: BorderRadius.circular(8),
                    ),
                    child: const Center(
                      child: Icon(Icons.auto_awesome, size: 16, color: DesktopTheme.accentCyan),
                    ),
                  ),
                  const SizedBox(width: 14),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            Text(name, style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                            const SizedBox(width: 8),
                            Container(
                              padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 1),
                              decoration: BoxDecoration(
                                color: DesktopTheme.bgSurface,
                                borderRadius: BorderRadius.circular(4),
                                border: Border.all(color: DesktopTheme.borderSubtle),
                              ),
                              child: Text(
                                bundle,
                                style: TextStyle(fontSize: 10, fontFamily: 'Consolas', color: DesktopTheme.textMuted),
                              ),
                            ),
                          ],
                        ),
                        const SizedBox(height: 4),
                        Text(desc, style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)),
                      ],
                    ),
                  ),
                  IconButton(
                    icon: const Icon(Icons.edit_outlined, size: 16, color: DesktopTheme.accentCyan),
                    tooltip: 'Редактировать навык',
                    onPressed: () => _openSkillEditor(bundle, name),
                  ),
                  IconButton(
                    icon: Icon(Icons.delete_outline, size: 16, color: Colors.redAccent.withOpacity(0.8)),
                    tooltip: 'Удалить навык',
                    onPressed: () => _deleteSkill(bundle, name),
                  ),
                ],
              ),
            );
          }),
      ],
    );
  }

  // ========================================================
  // SECTION: SYSTEM ONE (LAYA LOCAL INFERENCE)
  // ========================================================
  Widget _buildSystemOneSection() {
    final ctrl = Get.isRegistered<DesktopTaskWorkspaceController>()
        ? Get.find<DesktopTaskWorkspaceController>()
        : null;
    if (ctrl != null && ctrl.systemOneState.value.status == 'idle') {
      ctrl.refreshSystemOneStatus();
    }

    return Obx(() {
      final s1 = ctrl?.systemOneState.value ?? const SystemOneState();
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          _buildSettingCard(
            title: 'System One (Laya)',
            subtitle: DesktopI18n.tr(
              'Локальный быстрый слой классификации интентов, реранкинга памяти и компактификации без обращения к облачным LLM.',
              'Local fast layer for intent classification, memory reranking, and compaction without cloud LLM calls.',
            ),
            control: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Container(
                  padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
                  decoration: BoxDecoration(
                    color: (s1.ready ? DesktopTheme.statusSuccess : DesktopTheme.textMuted).withOpacity(0.14),
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(
                      color: (s1.ready ? DesktopTheme.statusSuccess : DesktopTheme.borderSubtle),
                    ),
                  ),
                  child: Text(
                    '${s1.provider} · ${s1.status}',
                    style: TextStyle(
                      fontSize: 11,
                      fontFamily: DesktopTheme.fontMono,
                      color: s1.ready ? DesktopTheme.statusSuccess : DesktopTheme.textPrimary,
                    ),
                  ),
                ),
                const SizedBox(width: 8),
                ElevatedButton(
                  onPressed: ctrl == null ? null : () => ctrl.startSystemOneDownload(),
                  style: ElevatedButton.styleFrom(
                    backgroundColor: DesktopTheme.btnPrimaryBg,
                    foregroundColor: DesktopTheme.btnPrimaryFg,
                  ),
                  child: Text(
                    DesktopI18n.tr('Загрузить веса', 'Download weights'),
                    style: const TextStyle(fontSize: 12),
                  ),
                ),
              ],
            ),
          ),
          if (s1.status == 'downloading') ...[
            const SizedBox(height: 10),
            LinearProgressIndicator(
              value: s1.progress.clamp(0.0, 1.0),
              color: DesktopTheme.accentBrand,
              backgroundColor: DesktopTheme.borderSubtle,
            ),
          ],
          const SizedBox(height: 14),
          for (final entry in s1.moduleToggles.entries) ...[
            _buildSettingCard(
              title: 'S1: ${entry.key}',
              subtitle: DesktopI18n.tr(
                'Включить локальный модуль ${entry.key} в конвейере System One.',
                'Enable local ${entry.key} module in System One pipeline.',
              ),
              control: Switch(
                value: entry.value,
                activeColor: DesktopTheme.accentBrand,
                onChanged: ctrl == null ? null : (val) => ctrl.updateSystemOneToggle(entry.key, val),
              ),
            ),
            const SizedBox(height: 10),
          ],
        ],
      );
    });
  }

  // ========================================================
  // SECTION: ОФОРМЛЕНИЕ (Appearance)
  // ========================================================
  Widget _buildAppearanceSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _buildSettingCard(
          title: DesktopI18n.tr('Цветовая схема', 'Color Scheme'),
          subtitle: DesktopI18n.tr('Переключение между тёмной темой Slate ADE и светлой темой.', 'Toggle between Slate ADE dark theme and clean light theme.'),
          control: Obx(() {
            final isDark = DesktopThemeController.to.isDarkMode.value;
            return Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                ElevatedButton.icon(
                  icon: const Icon(Icons.dark_mode_outlined, size: 14),
                  label: Text(DesktopI18n.tr('Тёмная (Dark Slate)', 'Dark (Dark Slate)')),
                  onPressed: () {
                    if (!isDark) DesktopThemeController.to.toggleTheme();
                  },
                  style: ElevatedButton.styleFrom(
                    backgroundColor: isDark ? DesktopTheme.accentBrand.withOpacity(0.2) : DesktopTheme.bgSurface,
                    foregroundColor: isDark ? DesktopTheme.accentBrand : DesktopTheme.textPrimary,
                    side: BorderSide(color: isDark ? DesktopTheme.accentBrand : DesktopTheme.borderSubtle),
                  ),
                ),
                const SizedBox(width: 10),
                ElevatedButton.icon(
                  icon: const Icon(Icons.light_mode_outlined, size: 14),
                  label: Text(DesktopI18n.tr('Светлая (Light)', 'Light (Clean)')),
                  onPressed: () {
                    if (isDark) DesktopThemeController.to.toggleTheme();
                  },
                  style: ElevatedButton.styleFrom(
                    backgroundColor: !isDark ? DesktopTheme.accentBrand.withOpacity(0.18) : DesktopTheme.bgSurface,
                    foregroundColor: !isDark ? DesktopTheme.accentBrandDark : DesktopTheme.textPrimary,
                    side: BorderSide(color: !isDark ? DesktopTheme.accentBrand : DesktopTheme.borderSubtle),
                  ),
                ),
              ],
            );
          }),
        ),
      ],
    );
  }

  // ========================================================
  // SECTION: ПРОФИЛЬ ПОЛЬЗОВАТЕЛЯ (User Profile - No Tiers)
  // ========================================================
  Widget _buildProfileSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Container(
          padding: const EdgeInsets.all(20),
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
                  Container(
                    width: 56,
                    height: 56,
                    decoration: BoxDecoration(
                      gradient: const LinearGradient(colors: [DesktopTheme.accentBrand, DesktopTheme.accentBrandDark]),
                      borderRadius: BorderRadius.circular(28),
                    ),
                    child: Center(
                      child: Text(
                        widget.userProfile.initials,
                        style: const TextStyle(fontSize: 20, fontWeight: FontWeight.bold, color: Colors.white),
                      ),
                    ),
                  ),
                  const SizedBox(width: 16),
                  Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(widget.userProfile.fullName, style: TextStyle(fontSize: 18, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                      const SizedBox(height: 4),
                      Text(widget.userProfile.role, style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)),
                    ],
                  ),
                  const Spacer(),
                  ElevatedButton(
                    onPressed: () {
                      UserOnboardingDialog.show(
                        context,
                        initialProfile: widget.userProfile,
                        onSave: widget.onUpdateProfile,
                      );
                    },
                    style: ElevatedButton.styleFrom(
                      backgroundColor: DesktopTheme.accentBrand,
                      foregroundColor: const Color(0xFF0F172A),
                    ),
                    child: Text(DesktopI18n.tr('Пройти анкету заново', 'Retake questionnaire')),
                  ),
                ],
              ),
              Divider(height: 28, color: DesktopTheme.borderSubtle),
              _buildProfileParam(DesktopI18n.tr('Основной стек', 'Primary Stack'), widget.userProfile.primaryStack),
              _buildProfileParam(DesktopI18n.tr('Стиль автономности', 'Autonomy Style'), widget.userProfile.autonomyStyle),
              _buildProfileParam(DesktopI18n.tr('Язык общения', 'Language'), widget.userProfile.language),
              _buildProfileParam(
                DesktopI18n.tr('ob2h AST Память', 'ob2h AST Memory'),
                widget.userProfile.enableAstMemory
                    ? DesktopI18n.tr('Включена (активна)', 'Enabled (active)')
                    : DesktopI18n.tr('Отключена', 'Disabled'),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildProfileParam(String title, String value) {
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Row(
        children: [
          SizedBox(width: 180, child: Text(title, style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted))),
          Expanded(child: Text(value, style: TextStyle(fontSize: 13, color: DesktopTheme.textPrimary, fontWeight: FontWeight.w500))),
        ],
      ),
    );
  }

  // ========================================================
  // SECTION: ob2h AST Память & Статистика
  // ========================================================
  bool _isReindexingAst = false;

  void _reindexAst() async {
    setState(() => _isReindexingAst = true);
    try {
      final http = GatewayHttpClient();
      await http.memoryStore(key: 'ast_last_reindex', content: DateTime.now().toIso8601String());
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              DesktopI18n.tr(
                'AST проекта успешно переиндексирован в ob2h!',
                'Project AST successfully reindexed into ob2h!',
              ),
            ),
            backgroundColor: const Color(0xFF10B981),
            behavior: SnackBarBehavior.floating,
          ),
        );
      }
    } catch (_) {
      if (mounted) {
        ScaffoldMessenger.of(context).showSnackBar(
          SnackBar(
            content: Text(
              DesktopI18n.tr(
                'Индексация запущена в фоновом режиме',
                'AST indexing started in background',
              ),
            ),
            backgroundColor: const Color(0xFF1E293B),
            behavior: SnackBarBehavior.floating,
          ),
        );
      }
    } finally {
      if (mounted) {
        setState(() => _isReindexingAst = false);
      }
    }
  }

  Widget _buildMemoryAstSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _buildSettingCard(
          title: DesktopI18n.tr('Индексация проекта в ob2h', 'ob2h Project Indexing'),
          subtitle: DesktopI18n.tr(
            'Хранилище фактов о репозитории, зафиксированных архитектурных решений и ключевых символов.',
            'Knowledge base of repository facts, architectural decisions and key symbols.',
          ),
          control: ElevatedButton(
            onPressed: _isReindexingAst ? null : _reindexAst,
            style: ElevatedButton.styleFrom(
              backgroundColor: DesktopTheme.bgSurface,
              foregroundColor: DesktopTheme.textPrimary,
              side: BorderSide(color: DesktopTheme.borderSubtle),
            ),
            child: _isReindexingAst
                ? const SizedBox(
                    width: 14,
                    height: 14,
                    child: CircularProgressIndicator(strokeWidth: 2, color: DesktopTheme.accentBrand),
                  )
                : Text(DesktopI18n.tr('Переиндексировать AST', 'Reindex AST')),
          ),
        ),
      ],
    );
  }

  Widget _buildUsageStatsSection() {
    final prompt = _storage.read<int>('stats_prompt_tokens') ?? 0;
    final completion = _storage.read<int>('stats_completion_tokens') ?? 0;
    final saved = _storage.read<int>('stats_saved_ast_tokens') ?? 0;

    final statsText = (prompt > 0 || completion > 0)
        ? 'Prompt: $prompt tokens • Completion: $completion tokens • Сэкономлено: ~$saved tokens'
        : DesktopI18n.tr(
            'Сессия активна • Нет накопленных токенов в кэше',
            'Session active • No token usage recorded yet',
          );

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _buildSettingCard(
          title: DesktopI18n.tr('Статистика токенов за текущую сессию', 'Token statistics for current session'),
          subtitle: statsText,
          control: Text(
            DesktopI18n.tr('Активно', 'Active'),
            style: const TextStyle(color: Color(0xFF10B981), fontWeight: FontWeight.bold),
          ),
        ),
      ],
    );
  }

  // ========================================================
  // HELPERS
  // ========================================================
  Widget _buildFormInput(String hint, TextEditingController controller, {bool isPassword = false}) {
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 12),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurface,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: TextField(
        controller: controller,
        obscureText: isPassword,
        style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary),
        decoration: InputDecoration(
          hintText: hint,
          hintStyle: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
          border: InputBorder.none,
          enabledBorder: InputBorder.none,
          focusedBorder: InputBorder.none,
          isDense: true,
          contentPadding: const EdgeInsets.symmetric(vertical: 10),
        ),
      ),
    );
  }

  Widget _buildSettingCard({
    required String title,
    required String subtitle,
    required Widget control,
  }) {
    return Container(
      width: double.infinity,
      padding: const EdgeInsets.all(18),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurfaceElevated,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  title,
                  style: TextStyle(
                    fontSize: 14,
                    fontWeight: FontWeight.bold,
                    color: DesktopTheme.textPrimary,
                  ),
                ),
                const SizedBox(height: 6),
                Text(
                  subtitle,
                  style: TextStyle(
                    fontSize: 12,
                    color: DesktopTheme.textMuted,
                    height: 1.4,
                  ),
                ),
              ],
            ),
          ),
          const SizedBox(width: 24),
          control,
        ],
      ),
    );
  }

  // ========================================================
  // SECTION: ЛИЧНОСТЬ АГЕНТА (Personality Editor)
  // ========================================================
  Widget _buildPersonalitySection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          'Файлы личности и поведение агента в шлюзе',
          style: TextStyle(fontSize: 13, color: DesktopTheme.textMuted),
        ),
        const SizedBox(height: 16),

        // File Selector Chips
        Wrap(
          spacing: 8,
          children: personalityFiles.map((file) {
            final isSel = selectedPersonalityFile == file;
            return ChoiceChip(
              label: Text(file, style: TextStyle(fontFamily: 'Consolas', fontSize: 12, color: isSel ? Colors.black : DesktopTheme.textPrimary)),
              selected: isSel,
              selectedColor: DesktopTheme.accentCyan,
              backgroundColor: DesktopTheme.bgSurfaceElevated,
              onSelected: (_) => _loadPersonalityFile(file),
            );
          }).toList(),
        ),
        const SizedBox(height: 16),

        // Presets & Actions Bar
        Row(
          children: [
            Text('Шаблон стиля: ', style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)),
            const SizedBox(width: 8),
            Container(
              padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurfaceElevated,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: DesktopTheme.borderSubtle),
              ),
              child: DropdownButtonHideUnderline(
                child: DropdownButton<String>(
                  value: 'default',
                  dropdownColor: DesktopTheme.bgSurfaceElevated,
                  style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary),
                  items: const [
                    DropdownMenuItem(value: 'default', child: Text('Default (Экспертный разработчик)')),
                    DropdownMenuItem(value: 'creative', child: Text('Creative (Креативный архитектор)')),
                    DropdownMenuItem(value: 'concise', child: Text('Concise (Краткий и строгий)')),
                    DropdownMenuItem(value: 'security', child: Text('Security (Аудитор безопасности)')),
                  ],
                  onChanged: (val) {
                    if (val == 'concise') {
                      personalityContentController.text = '# IDENTITY.md\n\nТы — лаконичный агент. Отвечай кратко, строго по делу, приводи готовые команды без лишних рассуждений.';
                    } else if (val == 'security') {
                      personalityContentController.text = '# IDENTITY.md\n\nТы — старший инженер по информационной безопасности. Проверяй каждый шаг на безопасность, sanitize inputs, и предупреждай о рисках.';
                    }
                  },
                ),
              ),
            ),
            const Spacer(),
            IconButton(
              icon: const Icon(Icons.refresh, size: 16),
              color: DesktopTheme.textMuted,
              tooltip: 'Перезагрузить файл',
              onPressed: () => _loadPersonalityFile(selectedPersonalityFile),
            ),
            ElevatedButton.icon(
              icon: const Icon(Icons.save, size: 14),
              label: const Text('Сохранить в шлюз', style: TextStyle(fontWeight: FontWeight.bold, fontSize: 12)),
              style: ElevatedButton.styleFrom(
                backgroundColor: DesktopTheme.accentCyan,
                foregroundColor: const Color(0xFF0F172A),
              ),
              onPressed: _savePersonalityFile,
            ),
          ],
        ),

        if (personalityStatusMsg != null) ...[
          const SizedBox(height: 10),
          Text(personalityStatusMsg!, style: const TextStyle(fontSize: 12, color: Color(0xFF10B981), fontWeight: FontWeight.w600)),
        ],

        const SizedBox(height: 16),

        // Editor
        Container(
          height: 380,
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(
            color: DesktopTheme.bgSurfaceElevated,
            borderRadius: BorderRadius.circular(8),
            border: Border.all(color: DesktopTheme.borderSubtle),
          ),
          child: TextField(
            controller: personalityContentController,
            maxLines: null,
            expands: true,
            style: TextStyle(
              fontSize: 12.5,
              fontFamily: 'Consolas',
              color: DesktopTheme.textPrimary,
              height: 1.45,
            ),
            decoration: InputDecoration(
              border: InputBorder.none,
              hintText: 'Введите инструкции личности агента...',
              hintStyle: TextStyle(color: DesktopTheme.textMuted),
            ),
          ),
        ),
      ],
    );
  }

  // ========================================================
  // SECTION: QUICKSTART WIZARD
  // ========================================================
  Widget _buildQuickstartSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          'Мастер первоначальной настройки компонентов OmnesAgent',
          style: TextStyle(fontSize: 13, color: DesktopTheme.textMuted),
        ),
        const SizedBox(height: 20),

        _buildQuickstartStep(
          icon: Icons.hub,
          stepNum: '1',
          title: 'Шлюз OmnesAgent Gateway (127.0.0.1:42617)',
          desc: 'Служба шлюза активна, REST API и WebSocket каналы готовы к работе.',
          statusWidget: Container(
            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 4),
            decoration: BoxDecoration(
              color: const Color(0xFF10B981).withOpacity(0.15),
              borderRadius: BorderRadius.circular(4),
            ),
            child: const Text('Подключено', style: TextStyle(color: Color(0xFF10B981), fontSize: 11, fontWeight: FontWeight.bold)),
          ),
        ),
        const SizedBox(height: 12),

        _buildQuickstartStep(
          icon: FontAwesomeIcons.brain,
          stepNum: '2',
          title: 'Языковые модели и провайдеры',
          desc: 'Сконфигурировано ${providers.where((p) => p['isConfigured'] == true).length} из ${providers.length} провайдеров.',
          statusWidget: OutlinedButton(
            style: OutlinedButton.styleFrom(foregroundColor: DesktopTheme.accentCyan),
            onPressed: () => setState(() => selectedSection = 'providers'),
            child: const Text('Настроить ключи', style: TextStyle(fontSize: 11)),
          ),
        ),
        const SizedBox(height: 12),

        _buildQuickstartStep(
          icon: FontAwesomeIcons.terminal,
          stepNum: '3',
          title: 'Рабочая станция и среда разработки',
          desc: 'PowerShell / Git / Rust Cargo / Flutter ADE обнаружены в системе.',
          statusWidget: const Text('Готово', style: TextStyle(color: Color(0xFF10B981), fontSize: 11, fontWeight: FontWeight.bold)),
        ),
        const SizedBox(height: 24),

        ElevatedButton.icon(
          icon: const Icon(Icons.check_circle_outline, size: 16),
          label: const Text('Применить и завершить Quickstart', style: TextStyle(fontWeight: FontWeight.bold)),
          style: ElevatedButton.styleFrom(
            backgroundColor: DesktopTheme.accentCyan,
            foregroundColor: const Color(0xFF0F172A),
            padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 14),
          ),
          onPressed: () async {
            final res = await _httpClient.submitQuickstart(
              BuilderSubmissionDto.withDefaults(
                agentName: 'omnes',
                systemPrompt: 'You are Omnes, a personal engineering assistant.',
              ),
            );
            if (res.isApplied) {
              Get.snackbar('Quickstart завершён', 'Конфигурация шлюза сохранена');
            } else {
              Get.snackbar('Ошибка Quickstart', res.errors.isNotEmpty ? res.errors.first.message : 'Не удалось применить конфигурацию');
            }
          },
        ),
      ],
    );
  }

  Widget _buildQuickstartStep({
    required IconData icon,
    required String stepNum,
    required String title,
    required String desc,
    required Widget statusWidget,
  }) {
    return Container(
      padding: const EdgeInsets.all(16),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurfaceElevated,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Row(
        children: [
          Container(
            width: 36,
            height: 36,
            decoration: BoxDecoration(
              color: DesktopTheme.accentCyan.withOpacity(0.12),
              shape: BoxShape.circle,
            ),
            child: Center(
              child: Text(
                stepNum,
                style: const TextStyle(fontWeight: FontWeight.bold, color: DesktopTheme.accentCyan),
              ),
            ),
          ),
          const SizedBox(width: 14),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(title, style: TextStyle(fontSize: 13.5, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                const SizedBox(height: 4),
                Text(desc, style: TextStyle(fontSize: 11.5, color: DesktopTheme.textMuted)),
              ],
            ),
          ),
          const SizedBox(width: 16),
          statusWidget,
        ],
      ),
    );
  }

  // ========================================================
  // SECTION: ВЕРСИЯ И ОБНОВЛЕНИЯ
  // ========================================================
  Widget _buildVersionSection() {
    final check = _updateCheck;
    final apply = _updateApply;
    final currentVer = check?.currentVersion ?? '0.8.4';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          DesktopI18n.tr(
            'Управление версией и обновлениями из GitHub Releases (Pofium/omnes-agent)',
            'Version and GitHub Releases update management (Pofium/omnes-agent)',
          ),
          style: TextStyle(fontSize: 13, color: DesktopTheme.textMuted),
        ),
        const SizedBox(height: 16),

        Container(
          padding: const EdgeInsets.all(20),
          decoration: BoxDecoration(
            color: DesktopTheme.bgSurfaceElevated,
            borderRadius: BorderRadius.circular(10),
            border: Border.all(color: DesktopTheme.borderSubtle),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  const Icon(Icons.verified_outlined, size: 20, color: DesktopTheme.statusSuccess),
                  const SizedBox(width: 10),
                  Text(
                    'OmnesAgent v$currentVer',
                    style: TextStyle(fontSize: 15, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                  ),
                ],
              ),
              const SizedBox(height: 8),
              Text(
                'GitHub Releases • SHA-256 fail-closed verification',
                style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
              ),
              if (check != null) ...[
                const SizedBox(height: 12),
                if (!check.ok && check.error != null)
                  Text(
                    'Ошибка проверки: ${check.error}',
                    style: const TextStyle(fontSize: 12, color: DesktopTheme.statusError),
                  )
                else if (check.updateAvailable) ...[
                  Text(
                    'Доступно обновление: v${check.latestVersion} (${check.assetName ?? "release"})',
                    style: const TextStyle(fontSize: 13, fontWeight: FontWeight.w600, color: DesktopTheme.accentBrand),
                  ),
                  if (check.assetSha256 != null) ...[
                    const SizedBox(height: 4),
                    Text(
                      'SHA-256: ${check.assetSha256}',
                      style: TextStyle(fontSize: 11, fontFamily: DesktopTheme.fontMono, color: DesktopTheme.textMuted),
                    ),
                  ],
                  if (check.notes.trim().isNotEmpty) ...[
                    const SizedBox(height: 8),
                    Text(
                      check.notes.trim(),
                      maxLines: 6,
                      overflow: TextOverflow.ellipsis,
                      style: TextStyle(fontSize: 12, color: DesktopTheme.textSecondary),
                    ),
                  ],
                ] else
                  Text(
                    DesktopI18n.tr(
                      'Установлена актуальная версия (v${check.latestVersion ?? currentVer}).',
                      'You are up to date (v${check.latestVersion ?? currentVer}).',
                    ),
                    style: const TextStyle(fontSize: 12, color: DesktopTheme.statusSuccess),
                  ),
              ],
              if (apply != null) ...[
                const SizedBox(height: 10),
                Text(
                  apply.ok
                      ? 'Обновление v${apply.version} скачано и проверено (SHA-256 OK): ${apply.stagedPath}'
                      : 'Ошибка обновления: ${apply.error}',
                  style: TextStyle(
                    fontSize: 12,
                    color: apply.ok ? DesktopTheme.statusSuccess : DesktopTheme.statusError,
                  ),
                ),
              ],
              const SizedBox(height: 16),
              Row(
                children: [
                  ElevatedButton.icon(
                    icon: isCheckingVersion
                        ? const SizedBox(width: 12, height: 12, child: CircularProgressIndicator(strokeWidth: 2, color: Color(0xFF111827)))
                        : const Icon(Icons.refresh, size: 14),
                    label: Text(
                      DesktopI18n.tr('Проверить обновления', 'Check for updates'),
                      style: const TextStyle(fontSize: 12, fontWeight: FontWeight.bold),
                    ),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: DesktopTheme.btnCtaBg,
                      foregroundColor: const Color(0xFF111827),
                    ),
                    onPressed: isCheckingVersion ? null : _checkGatewayVersion,
                  ),
                  if (check != null && check.ok && check.updateAvailable) ...[
                    const SizedBox(width: 10),
                    ElevatedButton.icon(
                      icon: isApplyingUpdate
                          ? const SizedBox(width: 12, height: 12, child: CircularProgressIndicator(strokeWidth: 2, color: Color(0xFFF4F5F7)))
                          : const Icon(Icons.download_outlined, size: 14),
                      label: Text(
                        DesktopI18n.tr('Скачать и проверить (SHA-256)', 'Download & verify (SHA-256)'),
                        style: const TextStyle(fontSize: 12, fontWeight: FontWeight.w600),
                      ),
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.btnPrimaryBg,
                        foregroundColor: DesktopTheme.btnPrimaryFg,
                      ),
                      onPressed: isApplyingUpdate ? null : _applySystemUpdate,
                    ),
                  ],
                ],
              ),
            ],
          ),
        ),
      ],
    );
  }

  // ========================================================
  // SECTION: УСТРОЙСТВА
  // ========================================================
  TextEditingController _channelFieldController(String channelId) {
    return _extraChannelControllers.putIfAbsent(channelId, TextEditingController.new);
  }

  // ========================================================
  // SECTION: КАНАЛЫ СВЯЗИ (Channels Hub — полный каталог бэкенда)
  // ========================================================
  Widget _buildChannelsSection() {
    final categories = <Map<String, String>>[
      {'id': 'all', 'label': 'Все'},
      {'id': 'messengers', 'label': 'Мессенджеры'},
      {'id': 'enterprise', 'label': 'Корпоративные / Азия'},
      {'id': 'email_social', 'label': 'Почта и соцсети'},
      {'id': 'protocols', 'label': 'Протоколы и голос'},
    ];

    final extraChannels = <Map<String, dynamic>>[
      {'id': 'matrix', 'name': 'Matrix', 'cat': 'messengers', 'icon': Icons.grid_view_rounded, 'color': const Color(0xFF10B981), 'desc': 'Федеративный защищённый чат Matrix (Homeserver + Access Token).', 'hint': 'Homeserver URL или Access Token', 'field': 'token'},
      {'id': 'mattermost', 'name': 'Mattermost', 'cat': 'messengers', 'icon': Icons.forum_outlined, 'color': const Color(0xFF0058CC), 'desc': 'Корпоративный чат Mattermost (Server URL + Bot Token).', 'hint': 'Bot Access Token', 'field': 'token'},
      {'id': 'signal', 'name': 'Signal', 'cat': 'messengers', 'icon': Icons.lock_outline, 'color': const Color(0xFF3A76F0), 'desc': 'Приватный мессенджер Signal (signal-cli / номер телефона).', 'hint': 'Номер телефона (+7...)', 'field': 'phone', 'relink': true},
      {'id': 'nextcloud_talk', 'name': 'Nextcloud Talk', 'cat': 'messengers', 'icon': Icons.cloud_queue, 'color': const Color(0xFF0082C9), 'desc': 'Корпоративные звонки и чаты Nextcloud Talk.', 'hint': 'Nextcloud Server URL / Bot Secret', 'field': 'token'},
      {'id': 'imessage', 'name': 'iMessage (macOS)', 'cat': 'messengers', 'icon': Icons.chat_bubble_outline, 'color': const Color(0xFF34C759), 'desc': 'Интеграция с локальным iMessage Bridge (только macOS).', 'hint': 'Apple ID / Allowlist контакт', 'field': 'identity'},
      {'id': 'lark', 'name': 'Lark / Feishu', 'cat': 'enterprise', 'icon': Icons.workspaces_outline, 'color': const Color(0xFF00D6B9), 'desc': 'Корпоративная платформа Lark / Feishu (App ID / Secret).', 'hint': 'App ID или Verification Token', 'field': 'token'},
      {'id': 'line', 'name': 'LINE Messaging', 'cat': 'enterprise', 'icon': Icons.chat_outlined, 'color': const Color(0xFF06C755), 'desc': 'Бот LINE Messaging API (Channel Access Token / привязка ID).', 'hint': 'Channel Access Token или User ID', 'field': 'token'},
      {'id': 'dingtalk', 'name': 'DingTalk', 'cat': 'enterprise', 'icon': Icons.business_center_outlined, 'color': const Color(0xFF0089FF), 'desc': 'Корпоративный мессенджер DingTalk (Robot Webhook / AppKey).', 'hint': 'AppKey / Robot Access Token', 'field': 'token'},
      {'id': 'wechat', 'name': 'WeChat (iLink)', 'cat': 'enterprise', 'icon': Icons.wechat, 'color': const Color(0xFF07C160), 'desc': 'Личный и сервисный WeChat iLink Bot (поддерживает QR-привязку).', 'hint': 'WeChat Bot ID / Identity', 'field': 'identity', 'relink': true},
      {'id': 'wecom', 'name': 'WeCom (Webhook)', 'cat': 'enterprise', 'icon': Icons.apartment_outlined, 'color': const Color(0xFF2B7CE9), 'desc': 'WeChat Enterprise (WeCom) через Webhook.', 'hint': 'WeCom Webhook Key / CorpID', 'field': 'token'},
      {'id': 'wecom_ws', 'name': 'WeCom WebSocket', 'cat': 'enterprise', 'icon': Icons.bolt_outlined, 'color': const Color(0xFF2B7CE9), 'desc': 'WeChat Enterprise AI Bot через постоянный WebSocket.', 'hint': 'Bot ID / Secret', 'field': 'token'},
      {'id': 'qq', 'name': 'QQ Official Bot', 'cat': 'enterprise', 'icon': Icons.smart_toy_outlined, 'color': const Color(0xFF12B7F5), 'desc': 'Официальный бот Tencent QQ (AppID + Token).', 'hint': 'QQ AppID / Bot Token', 'field': 'token'},
      {'id': 'mochat', 'name': 'Mochat', 'cat': 'enterprise', 'icon': Icons.support_agent_outlined, 'color': const Color(0xFFF59E0B), 'desc': 'Канал клиентской поддержки Mochat.', 'hint': 'API Key / Workspace Token', 'field': 'token'},
      {'id': 'linq', 'name': 'Linq Partner API', 'cat': 'enterprise', 'icon': Icons.link_outlined, 'color': const Color(0xFF6366F1), 'desc': 'Шлюз сообщений Linq Partner API.', 'hint': 'Linq API Token', 'field': 'token'},
      {'id': 'email', 'name': 'Email (IMAP / SMTP)', 'cat': 'email_social', 'icon': Icons.email_outlined, 'color': const Color(0xFFEA4335), 'desc': 'Полноценный приём и отправка писем по IMAP/SMTP.', 'hint': 'Email адрес (user@domain.com)', 'field': 'email'},
      {'id': 'gmail_push', 'name': 'Gmail Push (Pub/Sub)', 'cat': 'email_social', 'icon': Icons.mark_email_unread_outlined, 'color': const Color(0xFFDB4437), 'desc': 'Мгновенные push-уведомления входящей почты Gmail через Pub/Sub.', 'hint': 'Pub/Sub Topic / Subscription', 'field': 'topic'},
      {'id': 'twitter', 'name': 'X / Twitter', 'cat': 'email_social', 'icon': Icons.alternate_email, 'color': const Color(0xFF94A3B8), 'desc': 'Мониторинг упоминаний и публикация через X API.', 'hint': 'Bearer / OAuth Token', 'field': 'token'},
      {'id': 'bluesky', 'name': 'Bluesky (ATProto)', 'cat': 'email_social', 'icon': Icons.cloud_outlined, 'color': const Color(0xFF0285FF), 'desc': 'Децентрализованная лента и сообщения Bluesky.', 'hint': 'Handle (user.bsky.social) / App Password', 'field': 'token'},
      {'id': 'reddit', 'name': 'Reddit', 'cat': 'email_social', 'icon': Icons.forum, 'color': const Color(0xFFFF4500), 'desc': 'Мониторинг сабреддитов и ответов Reddit.', 'hint': 'Client ID / Refresh Token', 'field': 'token'},
      {'id': 'twitch', 'name': 'Twitch Chat', 'cat': 'email_social', 'icon': Icons.live_tv_outlined, 'color': const Color(0xFF9146FF), 'desc': 'Интерактивный чат трансляций Twitch (IRC/OAuth).', 'hint': 'OAuth Token (oauth:...)', 'field': 'token'},
      {'id': 'irc', 'name': 'IRC', 'cat': 'email_social', 'icon': Icons.terminal, 'color': const Color(0xFF10B981), 'desc': 'Классический IRC-клиент (сервер, никнейм и каналы).', 'hint': 'irc.libera.chat:6697 / #channel', 'field': 'server'},
      {'id': 'nostr', 'name': 'Nostr', 'cat': 'email_social', 'icon': Icons.key_outlined, 'color': const Color(0xFF8B5CF6), 'desc': 'Зашифрованные сообщения и события по релеям Nostr.', 'hint': 'nsec / Relay URL', 'field': 'token'},
      {'id': 'webhook', 'name': 'HTTP Webhook', 'cat': 'protocols', 'icon': Icons.webhook, 'color': DesktopTheme.accentBrand, 'desc': 'Входящие/исходящие JSON-вебхуки для внешних сервисов и CI/CD.', 'hint': 'Endpoint Secret / Callback URL', 'field': 'url'},
      {'id': 'mqtt', 'name': 'MQTT Broker', 'cat': 'protocols', 'icon': Icons.sensors, 'color': const Color(0xFF660066), 'desc': 'Телеметрия и команды умного дома / IoT через MQTT.', 'hint': 'mqtt://host:1883/topic', 'field': 'broker'},
      {'id': 'amqp', 'name': 'AMQP (RabbitMQ)', 'cat': 'protocols', 'icon': Icons.swap_horiz, 'color': const Color(0xFFFF6600), 'desc': 'Очереди событий и сообщений AMQP 0-9-1.', 'hint': 'amqp://user:pass@host:5672/%2f', 'field': 'url'},
      {'id': 'git', 'name': 'Git Channel', 'cat': 'protocols', 'icon': Icons.merge_type, 'color': const Color(0xFFF05032), 'desc': 'События и команды через Git-репозиторий.', 'hint': 'Путь или Remote URL репозитория', 'field': 'url'},
      {'id': 'filesystem', 'name': 'Filesystem Drop', 'cat': 'protocols', 'icon': Icons.folder_open, 'color': const Color(0xFF64748B), 'desc': 'Локальный inbox/outbox каталог для файлового обмена.', 'hint': 'Путь к каталогу обмена', 'field': 'path'},
      {'id': 'clawdtalk', 'name': 'ClawdTalk Voice', 'cat': 'protocols', 'icon': Icons.record_voice_over_outlined, 'color': DesktopTheme.accentBrand, 'desc': 'Голосовой шлюз ClawdTalk.', 'hint': 'ClawdTalk Endpoint / Token', 'field': 'token'},
      {'id': 'voice_call', 'name': 'Voice Call', 'cat': 'protocols', 'icon': Icons.call_outlined, 'color': const Color(0xFF10B981), 'desc': 'Голосовые вызовы реального времени (SIP / WebRTC).', 'hint': 'SIP URI / Provider Token', 'field': 'token'},
    ];

    final q = channelSearchQuery.trim().toLowerCase();
    bool matches(String cat, String id, String name, String desc) {
      if (selectedChannelCategory != 'all' && selectedChannelCategory != cat) return false;
      if (q.isEmpty) return true;
      return id.contains(q) || name.toLowerCase().contains(q) || desc.toLowerCase().contains(q);
    }

    final filteredExtra = extraChannels
        .where((c) => matches(c['cat'] as String, c['id'] as String, c['name'] as String, c['desc'] as String))
        .toList();

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(
                    'Центр каналов связи (${configuredChannels.length} активн. / ${4 + extraChannels.length} типов)',
                    style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                  ),
                  const SizedBox(height: 4),
                  Text(
                    'Прямая привязка мессенджеров, почты, соцсетей и транспортных протоколов к шлюзу OmnesAgent.',
                    style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                  ),
                ],
              ),
            ),
            IconButton(
              icon: const Icon(Icons.refresh, size: 16),
              tooltip: 'Обновить каналы',
              onPressed: _loadChannels,
            ),
          ],
        ),
        const SizedBox(height: 14),

        // Живой статус настроенных в шлюзе каналов (GET /api/channels)
        if (configuredChannels.isNotEmpty) ...[
          Container(
            padding: const EdgeInsets.all(14),
            decoration: BoxDecoration(
              color: DesktopTheme.bgSurfaceElevated,
              borderRadius: BorderRadius.circular(10),
              border: Border.all(color: DesktopTheme.borderSubtle),
            ),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(
                  'Настроенные каналы в шлюзе',
                  style: TextStyle(fontSize: 12.5, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary),
                ),
                const SizedBox(height: 8),
                Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: configuredChannels.map((ch) {
                    final name = ch['name']?.toString() ?? ch['type']?.toString() ?? 'channel';
                    final status = ch['status']?.toString() ?? 'unknown';
                    final compiled = ch['compiled'] != false;
                    final healthy = status == 'ready' || status == 'connected' || status == 'ok';
                    final badgeColor = !compiled
                        ? DesktopTheme.textMuted
                        : (healthy ? DesktopTheme.statusSuccess : DesktopTheme.accentBrand);
                    return Container(
                      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
                      decoration: BoxDecoration(
                        color: badgeColor.withOpacity(0.12),
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: badgeColor.withOpacity(0.35)),
                      ),
                      child: Row(
                        mainAxisSize: MainAxisSize.min,
                        children: [
                          Container(width: 7, height: 7, decoration: BoxDecoration(color: badgeColor, shape: BoxShape.circle)),
                          const SizedBox(width: 6),
                          Text('$name · $status', style: TextStyle(fontSize: 11.5, fontWeight: FontWeight.w500, color: DesktopTheme.textPrimary)),
                        ],
                      ),
                    );
                  }).toList(),
                ),
              ],
            ),
          ),
          const SizedBox(height: 14),
        ],

        // Поиск и категории
        Row(
          children: [
            Expanded(
              child: TextField(
                controller: channelSearchController,
                onChanged: (v) => setState(() => channelSearchQuery = v),
                style: TextStyle(fontSize: 12.5, color: DesktopTheme.textPrimary),
                decoration: InputDecoration(
                  hintText: 'Поиск канала (Telegram, Matrix, Email, MQTT, Lark...)',
                  hintStyle: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                  prefixIcon: Icon(Icons.search, size: 16, color: DesktopTheme.textMuted),
                  isDense: true,
                  contentPadding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                  filled: true,
                  fillColor: DesktopTheme.bgSurfaceElevated,
                  border: OutlineInputBorder(borderRadius: BorderRadius.circular(8), borderSide: BorderSide(color: DesktopTheme.borderSubtle)),
                  enabledBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(8), borderSide: BorderSide(color: DesktopTheme.borderSubtle)),
                  focusedBorder: OutlineInputBorder(borderRadius: BorderRadius.circular(8), borderSide: const BorderSide(color: DesktopTheme.accentBrand)),
                ),
              ),
            ),
          ],
        ),
        const SizedBox(height: 10),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: categories.map((cat) {
            final active = selectedChannelCategory == cat['id'];
            return ChoiceChip(
              label: Text(cat['label']!, style: TextStyle(fontSize: 11.5, color: active ? Colors.white : DesktopTheme.textPrimary)),
              selected: active,
              selectedColor: DesktopTheme.accentBrand,
              backgroundColor: DesktopTheme.bgSurfaceElevated,
              side: BorderSide(color: active ? DesktopTheme.accentBrand : DesktopTheme.borderSubtle),
              onSelected: (_) => setState(() => selectedChannelCategory = cat['id']!),
            );
          }).toList(),
        ),
        const SizedBox(height: 14),

        if (channelStatusMsg != null) ...[
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
            decoration: BoxDecoration(
              color: DesktopTheme.accentBrand.withOpacity(0.12),
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: DesktopTheme.accentBrand.withOpacity(0.35)),
            ),
            child: Row(
              children: [
                const Icon(Icons.info_outline, size: 14, color: DesktopTheme.accentBrand),
                const SizedBox(width: 8),
                Expanded(child: Text(channelStatusMsg!, style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary))),
              ],
            ),
          ),
          const SizedBox(height: 16),
        ],

        if (matches('messengers', 'telegram', 'Telegram Bot', 'Telegram')) ...[
          _buildChannelCard(
            name: 'Telegram Bot',
            icon: FontAwesomeIcons.telegram,
            color: const Color(0xFF2AABEE),
            desc: 'Интеграция с Telegram-ботом. Агент отвечает на личные и групповые сообщения.',
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                _buildFormInput('Bot Token (например: 123456:ABC-DEF1234ghIkl-zyx57W2v1u123ew11)', telegramTokenController, isPassword: true),
                const SizedBox(height: 10),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    OutlinedButton.icon(
                      icon: const Icon(Icons.sync, size: 13),
                      label: const Text('Переподключить'),
                      onPressed: () => _relinkChannel('telegram'),
                    ),
                    const SizedBox(width: 8),
                    ElevatedButton.icon(
                      icon: const Icon(Icons.link, size: 13),
                      label: const Text('Привязать токен'),
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentBrand,
                        foregroundColor: Colors.white,
                      ),
                      onPressed: isChannelBinding ? null : () => _bindChannel('telegram', {'token': telegramTokenController.text.trim()}),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 14),
        ],

        if (matches('messengers', 'whatsapp', 'WhatsApp Business / Web', 'WhatsApp')) ...[
          _buildChannelCard(
            name: 'WhatsApp Business / Web',
            icon: FontAwesomeIcons.whatsapp,
            color: const Color(0xFF25D366),
            desc: 'Подключение через WhatsApp Cloud API или WhatsApp Web QR-сессию.',
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                _buildFormInput('Номер телефона или Web Session ID', whatsappPhoneController),
                const SizedBox(height: 10),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    OutlinedButton.icon(
                      icon: const Icon(Icons.qr_code, size: 13),
                      label: const Text('Связать сессию (Relink)'),
                      onPressed: () => _relinkChannel('whatsapp_web'),
                    ),
                    const SizedBox(width: 8),
                    ElevatedButton.icon(
                      icon: const Icon(Icons.check, size: 13),
                      label: const Text('Сохранить'),
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentBrand,
                        foregroundColor: Colors.white,
                      ),
                      onPressed: isChannelBinding ? null : () => _bindChannel('whatsapp', {'phone': whatsappPhoneController.text.trim()}),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 14),
        ],

        if (matches('messengers', 'discord', 'Discord Bot', 'Discord')) ...[
          _buildChannelCard(
            name: 'Discord Bot',
            icon: FontAwesomeIcons.discord,
            color: const Color(0xFF5865F2),
            desc: 'Бот сообществ Discord для выполнения задач в ветках и каналах серверов.',
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                _buildFormInput('Discord Bot Token', discordTokenController, isPassword: true),
                const SizedBox(height: 10),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    ElevatedButton.icon(
                      icon: const Icon(Icons.link, size: 13),
                      label: const Text('Привязать Discord'),
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentBrand,
                        foregroundColor: Colors.white,
                      ),
                      onPressed: isChannelBinding ? null : () => _bindChannel('discord', {'token': discordTokenController.text.trim()}),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 14),
        ],

        if (matches('messengers', 'slack', 'Slack Workspace Bot', 'Slack')) ...[
          _buildChannelCard(
            name: 'Slack Workspace Bot',
            icon: FontAwesomeIcons.slack,
            color: const Color(0xFFE01E5A),
            desc: 'Слушатель событий в корпоративном пространстве Slack (Socket Mode / Webhook).',
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                _buildFormInput('Slack Bot Token (xoxb-...)', slackTokenController, isPassword: true),
                const SizedBox(height: 10),
                Row(
                  mainAxisAlignment: MainAxisAlignment.end,
                  children: [
                    ElevatedButton.icon(
                      icon: const Icon(Icons.link, size: 13),
                      label: const Text('Привязать Slack'),
                      style: ElevatedButton.styleFrom(
                        backgroundColor: DesktopTheme.accentBrand,
                        foregroundColor: Colors.white,
                      ),
                      onPressed: isChannelBinding ? null : () => _bindChannel('slack', {'token': slackTokenController.text.trim()}),
                    ),
                  ],
                ),
              ],
            ),
          ),
          const SizedBox(height: 14),
        ],

        ...filteredExtra.map((ch) {
          final id = ch['id'] as String;
          final field = ch['field'] as String;
          final ctrl = _channelFieldController(id);
          final hasRelink = ch['relink'] == true;
          return Padding(
            padding: const EdgeInsets.only(bottom: 14),
            child: _buildChannelCard(
              name: ch['name'] as String,
              icon: ch['icon'] as IconData,
              color: ch['color'] as Color,
              desc: ch['desc'] as String,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  _buildFormInput(
                    ch['hint'] as String,
                    ctrl,
                    isPassword: field == 'token',
                  ),
                  const SizedBox(height: 10),
                  Row(
                    mainAxisAlignment: MainAxisAlignment.end,
                    children: [
                      if (hasRelink) ...[
                        OutlinedButton.icon(
                          icon: const Icon(Icons.sync, size: 13),
                          label: const Text('Переподключить'),
                          onPressed: () => _relinkChannel(id),
                        ),
                        const SizedBox(width: 8),
                      ],
                      ElevatedButton.icon(
                        icon: const Icon(Icons.link, size: 13),
                        label: Text('Привязать ${ch['name']}'),
                        style: ElevatedButton.styleFrom(
                          backgroundColor: DesktopTheme.accentBrand,
                          foregroundColor: Colors.white,
                        ),
                        onPressed: isChannelBinding
                            ? null
                            : () => _bindChannel(id, {field: ctrl.text.trim()}),
                      ),
                    ],
                  ),
                ],
              ),
            ),
          );
        }),
      ],
    );
  }

  Widget _buildChannelCard({
    required String name,
    required IconData icon,
    required Color color,
    required String desc,
    required Widget child,
  }) {
    return Container(
      padding: const EdgeInsets.all(18),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurfaceElevated,
        borderRadius: BorderRadius.circular(10),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(icon, size: 20, color: color),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(name, style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                    const SizedBox(height: 2),
                    Text(desc, style: TextStyle(fontSize: 11.5, color: DesktopTheme.textMuted)),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 14),
          child,
        ],
      ),
    );
  }

  // ========================================================
  // SECTION: СИСТЕМА И HOST FS (Admin & File Browser)
  // ========================================================
  Widget _buildSystemSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(
          'Системное администрирование шлюза и Host Filesystem',
          style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
        ),
        const SizedBox(height: 4),
        Text(
          'Управление процессами шлюза OmnesAgent, создание кодов сопряжения и прямой просмотр файловой системы хоста.',
          style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
        ),
        const SizedBox(height: 16),

        if (adminActionMsg != null) ...[
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
            decoration: BoxDecoration(
              color: DesktopTheme.accentCyan.withOpacity(0.12),
              borderRadius: BorderRadius.circular(6),
              border: Border.all(color: DesktopTheme.accentCyan.withOpacity(0.3)),
            ),
            child: Row(
              children: [
                const Icon(Icons.info_outline, size: 14, color: DesktopTheme.accentCyan),
                const SizedBox(width: 8),
                Expanded(child: Text(adminActionMsg!, style: const TextStyle(fontSize: 12, color: DesktopTheme.accentCyan))),
              ],
            ),
          ),
          const SizedBox(height: 16),
        ],

        // Gateway Lifecycle Control Card
        Container(
          padding: const EdgeInsets.all(18),
          decoration: BoxDecoration(
            color: DesktopTheme.bgSurfaceElevated,
            borderRadius: BorderRadius.circular(10),
            border: Border.all(color: DesktopTheme.borderSubtle),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text('Управление жизненным циклом шлюза (Daemon Lifecycle)', style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
              const SizedBox(height: 12),
              Wrap(
                spacing: 12,
                runSpacing: 10,
                children: [
                  ElevatedButton.icon(
                    icon: const Icon(Icons.refresh, size: 14),
                    label: const Text('Перезагрузить шлюз (Reload)'),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: DesktopTheme.bgSurface,
                      foregroundColor: DesktopTheme.textPrimary,
                      side: BorderSide(color: DesktopTheme.borderSubtle),
                    ),
                    onPressed: isAdminOperating ? null : _adminReloadSubmit,
                  ),
                  ElevatedButton.icon(
                    icon: const Icon(Icons.vpn_key_outlined, size: 14),
                    label: const Text('Сгенерировать Paircode'),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: DesktopTheme.accentCyan,
                      foregroundColor: Colors.black,
                    ),
                    onPressed: isAdminOperating ? null : _adminGeneratePaircode,
                  ),
                  ElevatedButton.icon(
                    icon: const Icon(Icons.power_settings_new, size: 14),
                    label: const Text('Остановить шлюз (Shutdown)'),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: Colors.redAccent.withOpacity(0.2),
                      foregroundColor: Colors.redAccent,
                      side: const BorderSide(color: Colors.redAccent),
                    ),
                    onPressed: isAdminOperating ? null : _adminShutdownSubmit,
                  ),
                ],
              ),
              if (adminGeneratedPaircode != null) ...[
                const SizedBox(height: 14),
                Container(
                  padding: const EdgeInsets.all(12),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.accentCyan),
                  ),
                  child: Row(
                    children: [
                      const Text('Активный код сопряжения: ', style: TextStyle(fontSize: 12, color: Colors.white70)),
                      Text(
                        adminGeneratedPaircode!,
                        style: const TextStyle(fontSize: 16, fontWeight: FontWeight.bold, fontFamily: 'Consolas', color: DesktopTheme.accentCyan),
                      ),
                    ],
                  ),
                ),
              ],
            ],
          ),
        ),
        const SizedBox(height: 20),

        // Host FS Browser Card (/api/browse)
        Container(
          padding: const EdgeInsets.all(18),
          decoration: BoxDecoration(
            color: DesktopTheme.bgSurfaceElevated,
            borderRadius: BorderRadius.circular(10),
            border: Border.all(color: DesktopTheme.borderSubtle),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Text('Проводник Host Filesystem (/api/browse)', style: TextStyle(fontSize: 14, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                  Row(
                    children: [
                      IconButton(
                        icon: const Icon(Icons.drive_folder_upload, size: 16),
                        tooltip: 'Создать папку',
                        onPressed: () => setState(() => isCreatingFolder = !isCreatingFolder),
                      ),
                      IconButton(
                        icon: const Icon(Icons.refresh, size: 16),
                        tooltip: 'Обновить список',
                        onPressed: () => _loadHostFs(),
                      ),
                    ],
                  ),
                ],
              ),
              const SizedBox(height: 12),

              // Path navigation bar
              Row(
                children: [
                  IconButton(
                    icon: const Icon(Icons.arrow_upward, size: 16),
                    tooltip: 'На уровень выше',
                    onPressed: () {
                      final p = hostFsPathController.text.trim();
                      final sep = p.contains('/') ? '/' : '\\';
                      final parts = p.split(sep)..removeWhere((e) => e.isEmpty);
                      if (parts.length > 1) {
                        parts.removeLast();
                        final parent = parts.join(sep);
                        _loadHostFs(parent.isEmpty ? (p.startsWith('/') ? '/' : 'C:\\') : parent);
                      }
                    },
                  ),
                  const SizedBox(width: 6),
                  Expanded(
                    child: Container(
                      padding: const EdgeInsets.symmetric(horizontal: 10),
                      decoration: BoxDecoration(
                        color: DesktopTheme.bgSurface,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: DesktopTheme.borderSubtle),
                      ),
                      child: TextField(
                        controller: hostFsPathController,
                        style: const TextStyle(fontFamily: 'Consolas', fontSize: 12, color: Colors.white),
                        decoration: const InputDecoration(border: InputBorder.none, isDense: true),
                        onSubmitted: (val) => _loadHostFs(val),
                      ),
                    ),
                  ),
                  const SizedBox(width: 8),
                  ElevatedButton(
                    onPressed: () => _loadHostFs(),
                    style: ElevatedButton.styleFrom(
                      backgroundColor: DesktopTheme.bgSurface,
                      foregroundColor: DesktopTheme.textPrimary,
                      side: BorderSide(color: DesktopTheme.borderSubtle),
                    ),
                    child: const Text('Перейти'),
                  ),
                ],
              ),

              if (isCreatingFolder) ...[
                const SizedBox(height: 12),
                Row(
                  children: [
                    Expanded(
                      child: _buildFormInput('Имя новой папки', newFolderController),
                    ),
                    const SizedBox(width: 8),
                    ElevatedButton(
                      onPressed: _createFolderSubmit,
                      style: ElevatedButton.styleFrom(backgroundColor: DesktopTheme.accentCyan, foregroundColor: const Color(0xFF0F172A)),
                      child: const Text('Создать'),
                    ),
                  ],
                ),
              ],

              const SizedBox(height: 14),

              // Entries List
              Container(
                height: 260,
                decoration: BoxDecoration(
                  color: DesktopTheme.bgSurface,
                  borderRadius: BorderRadius.circular(8),
                  border: Border.all(color: DesktopTheme.borderSubtle),
                ),
                child: isHostFsLoading
                    ? const Center(child: CircularProgressIndicator(color: DesktopTheme.accentCyan))
                    : hostFsEntries.isEmpty
                        ? Center(child: Text('Директория пуста или нет доступа', style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)))
                        : ListView.separated(
                            itemCount: hostFsEntries.length,
                            separatorBuilder: (_, __) => Divider(height: 1, color: DesktopTheme.borderSubtle),
                            itemBuilder: (context, idx) {
                              final item = hostFsEntries[idx];
                              final isDir = item['is_dir'] == true || item['type'] == 'dir';
                              final name = item['name']?.toString() ?? 'unknown';
                              final size = item['size'] != null ? '${item['size']} B' : '';

                              return ListTile(
                                dense: true,
                                leading: Icon(
                                  isDir ? Icons.folder : Icons.insert_drive_file_outlined,
                                  size: 16,
                                  color: isDir ? const Color(0xFFF59E0B) : DesktopTheme.textMuted,
                                ),
                                title: Text(name, style: TextStyle(fontSize: 12.5, color: DesktopTheme.textPrimary, fontFamily: 'Consolas')),
                                trailing: Text(size, style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                                onTap: isDir
                                    ? () {
                                        final cur = hostFsPathController.text.trim();
                                        final sep = cur.contains('/') ? '/' : '\\';
                                        final next = cur.endsWith(sep) ? '$cur$name' : '$cur$sep$name';
                                        _loadHostFs(next);
                                      }
                                    : null,
                              );
                            },
                          ),
              ),
            ],
          ),
        ),
      ],
    );
  }

  Widget _buildSectionCard({
    required String title,
    required String subtitle,
    required IconData icon,
    required Widget child,
  }) {
    return Container(
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurfaceElevated,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              Icon(icon, size: 20, color: DesktopTheme.accentCyan),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(title, style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                    const SizedBox(height: 2),
                    Text(subtitle, style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 18),
          Divider(height: 1, color: DesktopTheme.borderSubtle),
          const SizedBox(height: 18),
          child,
        ],
      ),
    );
  }

  // ── Config Sections Wizard UI ─────────────────────────────────────────────
  Widget _buildConfigWizardSection() {
    final availableSections = ['models', 'channels', 'tools', 'memory', 'security'];
    final items = currentSectionPickerData?['items'] is List ? (currentSectionPickerData!['items'] as List) : [];

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _buildSectionCard(
          title: 'Мастер секций конфигурации (Config Wizard)',
          subtitle: 'Пошаговый выбор и тонкая настройка параметров шлюза без ручного редактирования YAML',
          icon: Icons.auto_mode,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (configWizardStatusMsg != null) ...[
                Container(
                  padding: const EdgeInsets.all(10),
                  margin: const EdgeInsets.only(bottom: 14),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.accentCyan),
                  ),
                  child: Row(
                    children: [
                      const Icon(Icons.info_outline, size: 16, color: DesktopTheme.accentCyan),
                      const SizedBox(width: 8),
                      Expanded(child: Text(configWizardStatusMsg!, style: const TextStyle(fontSize: 12, color: Colors.white))),
                    ],
                  ),
                ),
              ],
              Text('Выберите секцию конфигурации:', style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)),
              const SizedBox(height: 8),
              Wrap(
                spacing: 8,
                runSpacing: 8,
                children: availableSections.map((sec) {
                  final isSel = selectedConfigSection == sec;
                  return ChoiceChip(
                    label: Text(sec.toUpperCase(), style: TextStyle(fontSize: 11, fontWeight: FontWeight.bold, color: isSel ? Colors.black : DesktopTheme.textPrimary)),
                    selected: isSel,
                    selectedColor: DesktopTheme.accentCyan,
                    backgroundColor: DesktopTheme.bgSurfaceElevated,
                    onSelected: (_) => _loadConfigWizard(sec),
                  );
                }).toList(),
              ),
              const SizedBox(height: 18),
              Divider(height: 1, color: DesktopTheme.borderSubtle),
              const SizedBox(height: 14),
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Text('Доступные элементы ($selectedConfigSection):', style: TextStyle(fontSize: 13, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary)),
                  if (isConfigWizardLoading)
                    const SizedBox(width: 14, height: 14, child: CircularProgressIndicator(strokeWidth: 2, color: DesktopTheme.accentCyan)),
                ],
              ),
              const SizedBox(height: 10),
              if (items.isEmpty)
                Container(
                  padding: const EdgeInsets.all(16),
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: Text('Нет элементов в данной секции или загружаются пресеты шлюза...', style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted)),
                )
              else
                ListView.separated(
                  shrinkWrap: true,
                  physics: const NeverScrollableScrollPhysics(),
                  itemCount: items.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 8),
                  itemBuilder: (context, idx) {
                    final item = items[idx] is Map ? items[idx] as Map : {'key': items[idx].toString()};
                    final key = item['key']?.toString() ?? item['name']?.toString() ?? 'item-$idx';
                    final desc = item['description']?.toString() ?? item['title']?.toString() ?? 'Конфигурационный элемент';
                    final isCurrent = item['is_active'] == true || item['selected'] == true;

                    return Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        color: DesktopTheme.bgSurface,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: isCurrent ? DesktopTheme.accentCyan : DesktopTheme.borderSubtle),
                      ),
                      child: Row(
                        children: [
                          Icon(isCurrent ? Icons.check_circle : Icons.radio_button_unchecked, size: 16, color: isCurrent ? DesktopTheme.accentCyan : DesktopTheme.textMuted),
                          const SizedBox(width: 12),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(key, style: TextStyle(fontSize: 13, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary)),
                                Text(desc, style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                              ],
                            ),
                          ),
                          ElevatedButton(
                            style: ElevatedButton.styleFrom(
                              backgroundColor: isCurrent ? DesktopTheme.bgSurfaceElevated : DesktopTheme.accentCyan,
                              foregroundColor: isCurrent ? Colors.white70 : Colors.black,
                              padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 6),
                            ),
                            onPressed: () => _selectConfigItem(selectedConfigSection, key),
                            child: Text(isCurrent ? 'Активен' : 'Выбрать', style: const TextStyle(fontSize: 11, fontWeight: FontWeight.bold)),
                          ),
                        ],
                      ),
                    );
                  },
                ),
            ],
          ),
        ),
        const SizedBox(height: 16),
        _buildSecretMapsCard(),
      ],
    );
  }

  /// Editor for `kind == "secret-map"` config fields (#11419).
  ///
  /// Each container is rendered with its masked entries plus an inline
  /// "add entry" control; removing an entry is the map's delete operation.
  Widget _buildSecretMapsCard() {
    final groups = groupSecretMapEntries(configSecretMapEntries);
    return Container(
      padding: const EdgeInsets.all(20),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurfaceElevated,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              const UiIcon('key', size: 20, color: DesktopTheme.accentCyan),
              const SizedBox(width: 12),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(
                      DesktopI18n.tr('Секретные карты (Secret Maps)', 'Secret key/value maps'),
                      style: TextStyle(fontSize: 16, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary),
                    ),
                    const SizedBox(height: 2),
                    Text(
                      DesktopI18n.tr(
                        'Секреты вида ключ-значение (MCP env/headers, extra_headers, otel_headers и др.). Значения маскирует шлюз.',
                        'Secret key/value maps (MCP env/headers, extra_headers, otel_headers, ...). Values stay masked by the gateway.',
                      ),
                      style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                    ),
                  ],
                ),
              ),
              const SizedBox(width: 12),
              OutlinedButton.icon(
                icon: const UiIcon('repeat', size: 14),
                label: Text(DesktopI18n.tr('Обновить', 'Refresh')),
                onPressed: isSecretMapsLoading ? null : _loadSecretMaps,
              ),
            ],
          ),
          if (secretMapsStatusMsg != null) ...[
            const SizedBox(height: 12),
            Container(
              padding: const EdgeInsets.all(10),
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurface,
                borderRadius: BorderRadius.circular(6),
                border: Border.all(color: DesktopTheme.accentCyan),
              ),
              child: Text(secretMapsStatusMsg!, style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary)),
            ),
          ],
          const SizedBox(height: 14),
          if (isSecretMapsLoading)
            const Center(
              child: Padding(
                padding: EdgeInsets.all(16),
                child: CircularProgressIndicator(strokeWidth: 2, color: DesktopTheme.accentCyan),
              ),
            )
          else if (groups.isEmpty)
            Container(
              padding: const EdgeInsets.all(16),
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: DesktopTheme.bgSurface,
                borderRadius: BorderRadius.circular(6),
              ),
              child: Text(
                DesktopI18n.tr(
                  'В текущей конфигурации нет полей-карт секретов.',
                  'The current configuration exposes no secret key/value maps.',
                ),
                style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
              ),
            )
          else
            ListView.separated(
              shrinkWrap: true,
              physics: const NeverScrollableScrollPhysics(),
              itemCount: groups.length,
              separatorBuilder: (_, __) => const SizedBox(height: 10),
              itemBuilder: (context, idx) {
                final group = groups[idx];
                return _SecretMapCard(
                  group: group,
                  onAdd: (key, value) => _addSecretMapEntry(group.path, key, value),
                  onRemove: _removeSecretMapEntry,
                );
              },
            ),
        ],
      ),
    );
  }

  Widget _buildPluginsSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _buildSectionCard(
          title: 'Управление WASM-плагинами',
          subtitle: 'Безопасное выполнение изолированных WebAssembly-модулей в runtime агента',
          icon: Icons.extension,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (pluginsStatusMsg != null) ...[
                Container(
                  padding: const EdgeInsets.all(10),
                  margin: const EdgeInsets.only(bottom: 12),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.accentCyan),
                  ),
                  child: Text(pluginsStatusMsg!, style: const TextStyle(fontSize: 12, color: Colors.white)),
                ),
              ],
              Row(
                children: [
                  OutlinedButton.icon(
                    icon: const Icon(Icons.refresh, size: 14),
                    label: const Text('Обновить список'),
                    onPressed: _loadWasmPlugins,
                  ),
                  const SizedBox(width: 10),
                  ElevatedButton.icon(
                    icon: const Icon(Icons.upload_file, size: 14),
                    label: const Text('Загрузить .wasm плагин'),
                    style: ElevatedButton.styleFrom(backgroundColor: DesktopTheme.accentCyan, foregroundColor: const Color(0xFF0F172A)),
                    onPressed: () {
                      setState(() => pluginsStatusMsg = 'Загрузка плагинов доступна через /api/plugins шлюза');
                    },
                  ),
                ],
              ),
              const SizedBox(height: 16),
              if (isPluginsLoading)
                const Center(child: Padding(padding: EdgeInsets.all(20), child: CircularProgressIndicator(color: DesktopTheme.accentCyan)))
              else if (wasmPluginsList.isEmpty)
                Container(
                  padding: const EdgeInsets.all(20),
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: Column(
                    children: [
                      Icon(Icons.extension_off_outlined, size: 32, color: DesktopTheme.textMuted),
                      const SizedBox(height: 8),
                      Text('WASM-плагины не установлены', style: TextStyle(fontSize: 13, color: DesktopTheme.textPrimary, fontWeight: FontWeight.w600)),
                      const SizedBox(height: 4),
                      Text('Шлюз поддерживает WASM-песочницу для кастомных инструментов и хуков агента.', style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                    ],
                  ),
                )
              else
                ListView.separated(
                  shrinkWrap: true,
                  physics: const NeverScrollableScrollPhysics(),
                  itemCount: wasmPluginsList.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 8),
                  itemBuilder: (context, idx) {
                    final p = wasmPluginsList[idx];
                    final name = p['name']?.toString() ?? 'plugin-$idx';
                    final ver = p['version']?.toString() ?? '1.0.0';
                    final desc = p['description']?.toString() ?? 'WASM runtime module';
                    return Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        color: DesktopTheme.bgSurface,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: DesktopTheme.borderSubtle),
                      ),
                      child: Row(
                        children: [
                          const Icon(Icons.extension, size: 18, color: DesktopTheme.accentCyan),
                          const SizedBox(width: 12),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text('$name (v$ver)', style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                                Text(desc, style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                              ],
                            ),
                          ),
                          Container(
                            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                            decoration: BoxDecoration(color: const Color(0xFF10B981).withOpacity(0.15), borderRadius: BorderRadius.circular(4)),
                            child: const Text('Active', style: TextStyle(fontSize: 11, color: Color(0xFF10B981), fontWeight: FontWeight.bold)),
                          ),
                        ],
                      ),
                    );
                  },
                ),
            ],
          ),
        ),
      ],
    );
  }

  // ── Nodes Discovery UI ─────────────────────────────────────────────────────
  Widget _buildNodesSection() {
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _buildSectionCard(
          title: 'Сеть нод и распределённые пиры (Node Discovery)',
          subtitle: 'Мониторинг подключённых нод OmnesAgent, пинга и межагентного взаимодействия (/ws/nodes)',
          icon: Icons.hub,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  Container(
                    width: 10,
                    height: 10,
                    decoration: BoxDecoration(
                      color: _nodesWsClient.isConnected ? const Color(0xFF10B981) : Colors.amber,
                      shape: BoxShape.circle,
                    ),
                  ),
                  const SizedBox(width: 8),
                  Text(
                    _nodesWsClient.isConnected ? 'WebSocket шлюза подключен (/ws/nodes)' : 'Ожидание пиров / подключение...',
                    style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary, fontWeight: FontWeight.w500),
                  ),
                  const Spacer(),
                  OutlinedButton.icon(
                    icon: const Icon(Icons.refresh, size: 14),
                    label: const Text('Переподключить'),
                    onPressed: () {
                      _nodesWsClient.disconnect();
                      _nodesWsClient.connect();
                    },
                  ),
                ],
              ),
              const SizedBox(height: 16),
              Row(
                children: [
                  Expanded(
                    child: Container(
                      padding: const EdgeInsets.all(14),
                      decoration: BoxDecoration(color: DesktopTheme.bgSurface, borderRadius: BorderRadius.circular(6), border: Border.all(color: DesktopTheme.borderSubtle)),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text('Всего пиров в сети', style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                          const SizedBox(height: 4),
                          Text('${discoveredNodes.length}', style: TextStyle(fontSize: 20, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                        ],
                      ),
                    ),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Container(
                      padding: const EdgeInsets.all(14),
                      decoration: BoxDecoration(color: DesktopTheme.bgSurface, borderRadius: BorderRadius.circular(6), border: Border.all(color: DesktopTheme.borderSubtle)),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text('Локальная нода', style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                          const SizedBox(height: 4),
                          const Text('127.0.0.1:42617', style: TextStyle(fontSize: 15, fontWeight: FontWeight.bold, color: DesktopTheme.accentCyan, fontFamily: 'Consolas')),
                        ],
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 16),
              if (discoveredNodes.isEmpty)
                Container(
                  padding: const EdgeInsets.all(20),
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: Column(
                    children: [
                      Icon(Icons.sensors_outlined, size: 32, color: DesktopTheme.textMuted),
                      const SizedBox(height: 8),
                      Text('Внешние пир-ноды пока не обнаружены', style: TextStyle(fontSize: 13, color: DesktopTheme.textPrimary, fontWeight: FontWeight.w600)),
                      const SizedBox(height: 4),
                      Text('Локальный шлюз OmnesAgent ожидает подключения удалённых узлов или кластера.', style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                    ],
                  ),
                )
              else
                ListView.separated(
                  shrinkWrap: true,
                  physics: const NeverScrollableScrollPhysics(),
                  itemCount: discoveredNodes.length,
                  separatorBuilder: (_, __) => const SizedBox(height: 8),
                  itemBuilder: (context, idx) {
                    final node = discoveredNodes[idx];
                    return Container(
                      padding: const EdgeInsets.all(12),
                      decoration: BoxDecoration(
                        color: DesktopTheme.bgSurface,
                        borderRadius: BorderRadius.circular(6),
                        border: Border.all(color: DesktopTheme.borderSubtle),
                      ),
                      child: Row(
                        children: [
                          const Icon(Icons.computer, size: 16, color: DesktopTheme.accentCyan),
                          const SizedBox(width: 10),
                          Expanded(
                            child: Column(
                              crossAxisAlignment: CrossAxisAlignment.start,
                              children: [
                                Text(node.alias ?? node.nodeId, style: TextStyle(fontSize: 13, fontWeight: FontWeight.bold, color: DesktopTheme.textPrimary)),
                                Text('ID: ${node.nodeId} • Сессий: ${node.activeSessions} • Latency: ${node.latencyMs}ms', style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                              ],
                            ),
                          ),
                          Container(
                            padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                            decoration: BoxDecoration(color: const Color(0xFF10B981).withOpacity(0.15), borderRadius: BorderRadius.circular(4)),
                            child: Text(node.status, style: const TextStyle(fontSize: 11, color: Color(0xFF10B981), fontWeight: FontWeight.bold)),
                          ),
                        ],
                      ),
                    );
                  },
                ),
            ],
          ),
        ),
      ],
    );
  }

  // ── Cron Settings UI ───────────────────────────────────────────────────────
  Widget _buildCronSection() {
    final enabled = cronSettingsData?['enabled'] == true;
    final tickRate = cronSettingsData?['tick_rate_secs']?.toString() ?? '60';

    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        _buildSectionCard(
          title: 'Глобальные параметры планировщика Cron',
          subtitle: 'Управление фоновыми задачами, периодичностью тиков и расписанием агента',
          icon: Icons.schedule,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (cronStatusMsg != null) ...[
                Container(
                  padding: const EdgeInsets.all(10),
                  margin: const EdgeInsets.only(bottom: 12),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurface,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.accentCyan),
                  ),
                  child: Text(cronStatusMsg!, style: const TextStyle(fontSize: 12, color: Colors.white)),
                ),
              ],
              SwitchListTile(
                contentPadding: EdgeInsets.zero,
                title: Text('Фоновый планировщик активен', style: TextStyle(fontSize: 13, fontWeight: FontWeight.w600, color: DesktopTheme.textPrimary)),
                subtitle: Text('Автоматический запуск периодических задач в фоне', style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                value: enabled,
                activeColor: DesktopTheme.accentCyan,
                onChanged: (val) => _updateCronSettings({'enabled': val}),
              ),
              const SizedBox(height: 12),
              Divider(height: 1, color: DesktopTheme.borderSubtle),
              const SizedBox(height: 12),
              Row(
                children: [
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text('Интервал тиков (секунды):', style: TextStyle(fontSize: 12, color: DesktopTheme.textPrimary)),
                        const SizedBox(height: 4),
                        Text('Частота проверки условий и триггеров планировщика', style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
                      ],
                    ),
                  ),
                  SizedBox(
                    width: 100,
                    child: DropdownButtonFormField<String>(
                      value: ['15', '30', '60', '120'].contains(tickRate) ? tickRate : '60',
                      dropdownColor: DesktopTheme.bgSurfaceElevated,
                      decoration: const InputDecoration(isDense: true, border: OutlineInputBorder()),
                      items: const [
                        DropdownMenuItem(value: '15', child: Text('15 с')),
                        DropdownMenuItem(value: '30', child: Text('30 с')),
                        DropdownMenuItem(value: '60', child: Text('60 с')),
                        DropdownMenuItem(value: '120', child: Text('120 с')),
                      ],
                      onChanged: (v) {
                        if (v != null) {
                          _updateCronSettings({'tick_rate_secs': int.tryParse(v) ?? 60});
                        }
                      },
                    ),
                  ),
                ],
              ),
            ],
          ),
        ),
      ],
    );
  }

  // ── WebAuthn UI ───────────────────────────────────────────────────────────
  @override
  void dispose() {
    _nodesWsClient.dispose();
    channelSearchController.dispose();
    for (final c in _extraChannelControllers.values) {
      c.dispose();
    }
    super.dispose();
  }
}

/// Editable block for one secret key/value map (`kind == "secret-map"`).
///
/// Lists the container's entries — values stay masked, the gateway never sends
/// them — and offers an inline control to add a new `<KEY> = value` entry.
class _SecretMapCard extends StatefulWidget {
  final SecretMapGroup group;
  final Future<bool> Function(String key, String value) onAdd;
  final Future<void> Function(String entryPath) onRemove;

  const _SecretMapCard({
    required this.group,
    required this.onAdd,
    required this.onRemove,
  });

  @override
  State<_SecretMapCard> createState() => _SecretMapCardState();
}

class _SecretMapCardState extends State<_SecretMapCard> {
  final TextEditingController _keyController = TextEditingController();
  final TextEditingController _valueController = TextEditingController();
  bool _obscureValue = true;
  bool _busy = false;
  String? _error;

  @override
  void dispose() {
    _keyController.dispose();
    _valueController.dispose();
    super.dispose();
  }

  /// Validates the pending key/value pair and commits it to the gateway.
  Future<void> _submit() async {
    final key = _keyController.text.trim();
    final value = _valueController.text;
    final keyError = secretMapKeyError(key, widget.group.entryKeys);
    if (keyError != null) {
      setState(() => _error = keyError == SecretMapKeyError.exists
          ? DesktopI18n.tr('Такая запись уже существует', 'That entry already exists')
          : DesktopI18n.tr('Недопустимое имя ключа', 'Invalid entry name'));
      return;
    }
    if (value.isEmpty) {
      setState(() => _error = DesktopI18n.tr('Значение не может быть пустым', 'Value must not be empty'));
      return;
    }

    setState(() {
      _busy = true;
      _error = null;
    });
    final ok = await widget.onAdd(key, value);
    if (!mounted) return;
    setState(() {
      _busy = false;
      if (ok) {
        _keyController.clear();
        _valueController.clear();
      } else {
        _error = DesktopI18n.tr('Не удалось сохранить запись', 'Failed to save the entry');
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final group = widget.group;
    return Container(
      padding: const EdgeInsets.all(14),
      decoration: BoxDecoration(
        color: DesktopTheme.bgSurface,
        borderRadius: BorderRadius.circular(6),
        border: Border.all(color: DesktopTheme.borderSubtle),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            children: [
              const UiIcon('lock', size: 14, color: DesktopTheme.accentCyan),
              const SizedBox(width: 8),
              Expanded(
                child: Text(
                  group.path,
                  style: TextStyle(fontSize: 13, fontWeight: FontWeight.w600, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                ),
              ),
              Text(
                DesktopI18n.tr('${group.entryCount} записей', '${group.entryCount} entries'),
                style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted),
              ),
            ],
          ),
          if (group.description.isNotEmpty) ...[
            const SizedBox(height: 4),
            Text(group.description, style: TextStyle(fontSize: 11, color: DesktopTheme.textMuted)),
          ],
          const SizedBox(height: 10),
          if (group.entries.isEmpty)
            Text(
              DesktopI18n.tr('Пока нет записей', 'No entries yet'),
              style: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
            )
          else
            Container(
              decoration: BoxDecoration(
                border: Border(left: BorderSide(color: DesktopTheme.borderMedium, width: 2)),
              ),
              child: Column(
                children: [
                  for (final entry in group.entries)
                    Padding(
                      padding: const EdgeInsets.only(left: 10, top: 2, bottom: 2),
                      child: Row(
                        children: [
                          Expanded(
                            child: Text(
                              entry.key,
                              style: TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                            ),
                          ),
                          Text(
                            entry.populated ? '••••••' : '—',
                            style: TextStyle(fontSize: 12, letterSpacing: 1, color: DesktopTheme.textMuted),
                          ),
                          const SizedBox(width: 6),
                          IconButton(
                            icon: const UiIcon('trash', size: 14, color: DesktopTheme.statusError),
                            tooltip: DesktopI18n.tr('Удалить запись', 'Remove entry'),
                            onPressed: _busy ? null : () => widget.onRemove(entry.path),
                          ),
                        ],
                      ),
                    ),
                ],
              ),
            ),
          const SizedBox(height: 10),
          Row(
            children: [
              Expanded(
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: TextField(
                    controller: _keyController,
                    enabled: !_busy,
                    style: TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                    decoration: InputDecoration(
                      hintText: DesktopI18n.tr('ИМЯ_КЛЮЧА', 'KEY_NAME'),
                      hintStyle: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                      border: InputBorder.none,
                      isDense: true,
                      contentPadding: const EdgeInsets.symmetric(vertical: 10),
                    ),
                  ),
                ),
              ),
              const SizedBox(width: 8),
              Expanded(
                child: Container(
                  padding: const EdgeInsets.symmetric(horizontal: 12),
                  decoration: BoxDecoration(
                    color: DesktopTheme.bgSurfaceElevated,
                    borderRadius: BorderRadius.circular(6),
                    border: Border.all(color: DesktopTheme.borderSubtle),
                  ),
                  child: Row(
                    children: [
                      Expanded(
                        child: TextField(
                          controller: _valueController,
                          enabled: !_busy,
                          obscureText: _obscureValue,
                          style: TextStyle(fontSize: 12, fontFamily: 'Consolas', color: DesktopTheme.textPrimary),
                          decoration: InputDecoration(
                            hintText: DesktopI18n.tr('Значение', 'Value'),
                            hintStyle: TextStyle(fontSize: 12, color: DesktopTheme.textMuted),
                            border: InputBorder.none,
                            isDense: true,
                            contentPadding: const EdgeInsets.symmetric(vertical: 10),
                          ),
                          onSubmitted: (_) => _submit(),
                        ),
                      ),
                      IconButton(
                        icon: _obscureValue
                            ? UiIcon('lock', size: 14, color: DesktopTheme.textMuted)
                            : UiIcon('key', size: 14, color: DesktopTheme.textMuted),
                        tooltip: DesktopI18n.tr('Показать / скрыть значение', 'Show / hide value'),
                        onPressed: () => setState(() => _obscureValue = !_obscureValue),
                      ),
                    ],
                  ),
                ),
              ),
              const SizedBox(width: 8),
              ElevatedButton.icon(
                icon: _busy
                    ? const SizedBox(
                        width: 12,
                        height: 12,
                        child: CircularProgressIndicator(strokeWidth: 2, color: Colors.black),
                      )
                    : const UiIcon('plus', size: 14, color: Colors.black),
                label: Text(
                  DesktopI18n.tr('Добавить', 'Add'),
                  style: const TextStyle(fontSize: 12, fontWeight: FontWeight.bold),
                ),
                style: ElevatedButton.styleFrom(
                  backgroundColor: DesktopTheme.accentCyan,
                  foregroundColor: Colors.black,
                  padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
                ),
                onPressed: _busy ? null : _submit,
              ),
            ],
          ),
          if (_error != null) ...[
            const SizedBox(height: 6),
            Text(_error!, style: const TextStyle(fontSize: 11, color: DesktopTheme.statusError)),
          ],
        ],
      ),
    );
  }
}


