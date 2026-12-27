<script lang="ts">
  import {
    Check,
    Copy,
    Download,
    ExternalLink,
    FolderOpen,
    KeyRound,
    Loader2,
    Puzzle,
    RefreshCw,
    Sliders,
    Trash2,
    Upload,
    UserPlus,
    Users,
    X
  } from 'lucide-svelte';
  import type {
    AiProvider,
    ApiKeyInfo,
    GoogleDocsBundle,
    PluginActionResult,
    PluginInstallStatus,
    WorkspaceMember,
    WorkspaceRole
  } from '$lib/api/types';
  import SearchableSelect from './SearchableSelect.svelte';
  import { app, COLOR_THEME_OPTIONS, LANGUAGE_OPTIONS, type ColorTheme, type Language } from '$lib/stores/app.svelte';
  import {
    CITATION_KEY_PRESETS,
    copyToClipboard,
    formatPdfFilenameFromTemplate,
    generateCitationKeyFromTemplate,
    PDF_FILENAME_PRESETS
  } from '$lib/utils/format';

  const SAMPLE_PAPER = {
    authors: [
      { family: 'Vaswani', given: 'Ashish' },
      { family: 'Shazeer', given: 'Noam' }
    ],
    year: 2017,
    title: 'Attention Is All You Need',
    venue: 'NeurIPS'
  };

  const citationKeyPreview = $derived(
    generateCitationKeyFromTemplate(app.citationKeyTemplate, SAMPLE_PAPER)
  );
  const pdfFilenamePreview = $derived(
    formatPdfFilenameFromTemplate(app.pdfFilenameTemplate, SAMPLE_PAPER)
  );

  type SettingsTab = 'general' | 'ai' | 'plugins' | 'desktop' | 'api-keys' | 'members';

  let activeTab = $state<SettingsTab>('general');

  // Office Plugins & 1-click installer
  let pluginStatus = $state<PluginInstallStatus | null>(null);
  let wordServerOrigin = $state('');
  let wordResult = $state<PluginActionResult | null>(null);
  let loResult = $state<PluginActionResult | null>(null);
  let googleDocsBundle = $state<GoogleDocsBundle | null>(null);
  let pluginsBusy = $state(false);
  let copiedPluginFile = $state<string | null>(null);

  // AI Research Assistant local preferences
  let aiProvider = $state<AiProvider>('ollama');
  let aiProviderName = $state('');
  let aiBaseUrl = $state('http://127.0.0.1:11434');
  let aiChatPath = $state('');
  let aiEmbeddingsPath = $state('');
  let aiApiKeyHeader = $state('');
  let aiModel = $state('llama3.2');
  let aiEmbeddingModel = $state('nomic-embed-text');
  let aiApiKey = $state('');

  const CUSTOM_AI_PRESETS = [
    {
      label: 'OpenRouter',
      name: 'OpenRouter',
      baseUrl: 'https://openrouter.ai/api/v1',
      model: 'openai/gpt-4o-mini',
      embed: 'openai/text-embedding-3-small',
      chatPath: '',
      embedPath: ''
    },
    {
      label: 'DeepSeek',
      name: 'DeepSeek',
      baseUrl: 'https://api.deepseek.com',
      model: 'deepseek-chat',
      embed: '',
      chatPath: '',
      embedPath: ''
    },
    {
      label: 'Groq',
      name: 'Groq',
      baseUrl: 'https://api.groq.com/openai/v1',
      model: 'llama-3.3-70b-versatile',
      embed: '',
      chatPath: '',
      embedPath: ''
    },
    {
      label: 'LM Studio',
      name: 'LM Studio',
      baseUrl: 'http://127.0.0.1:1234',
      model: 'local-model',
      embed: 'text-embedding-nomic-embed-text-v1.5',
      chatPath: '',
      embedPath: ''
    }
  ];

  // Custom CSL upload
  let cslName = $state('');
  let cslXml = $state('');
  let cslBusy = $state(false);
  let cslFileEl = $state<HTMLInputElement | null>(null);

  // Desktop automation & sync
  let watchFolder = $state('');
  let autoExportBib = $state('');
  let obsidianVault = $state('');
  let syncServerUrl = $state('');
  let syncToken = $state('');
  let syncConfigured = $state(false);
  let desktopBusy = $state(false);

  // Server API Keys
  let apiKeys = $state<ApiKeyInfo[]>([]);
  let apiKeyName = $state('');
  let apiKeyExpiryDays = $state('');
  let newlyCreatedKey = $state<string | null>(null);
  let keysBusy = $state(false);

  // Server Workspace Members
  let members = $state<WorkspaceMember[]>([]);
  let inviteEmail = $state('');
  let inviteRole = $state<WorkspaceRole>('editor');
  let membersBusy = $state(false);
  let newGroupName = $state('');

  $effect(() => {
    if (app.settingsOpen) {
      activeTab = app.settingsTab;
      aiProvider = app.aiConfig.provider;
      aiProviderName = app.aiConfig.provider_name ?? '';
      aiBaseUrl =
        app.aiConfig.base_url ??
        (app.aiConfig.provider === 'ollama'
          ? 'http://127.0.0.1:11434'
          : app.aiConfig.provider === 'gemini'
            ? 'https://generativelanguage.googleapis.com'
            : app.aiConfig.provider === 'custom'
              ? ''
              : 'https://api.openai.com');
      aiChatPath = app.aiConfig.chat_path ?? '';
      aiEmbeddingsPath = app.aiConfig.embeddings_path ?? '';
      aiApiKeyHeader = app.aiConfig.api_key_header ?? '';
      aiModel = app.aiConfig.model;
      aiEmbeddingModel =
        app.aiConfig.embedding_model ??
        (app.aiConfig.provider === 'ollama'
          ? 'nomic-embed-text'
          : app.aiConfig.provider === 'gemini'
            ? 'text-embedding-004'
            : 'text-embedding-3-small');
      aiApiKey = app.aiConfig.api_key ?? '';
      void loadTabData();
    }
  });

  function saveAiPreferences(event: SubmitEvent) {
    event.preventDefault();
    app.setAiConfig({
      provider: aiProvider,
      provider_name: aiProvider === 'custom' ? aiProviderName.trim() || undefined : undefined,
      base_url: aiBaseUrl.trim() || undefined,
      chat_path: aiProvider === 'custom' ? aiChatPath.trim() || undefined : undefined,
      embeddings_path: aiProvider === 'custom' ? aiEmbeddingsPath.trim() || undefined : undefined,
      api_key_header: aiProvider === 'custom' ? aiApiKeyHeader.trim() || undefined : undefined,
      model: aiModel.trim() || 'llama3.2',
      api_key: aiApiKey.trim() || undefined,
      embedding_model: aiEmbeddingModel.trim() || undefined
    });
    app.notify('AI assistant settings saved locally', 'success');
  }

  async function loadTabData() {
    const wid = app.activeWorkspaceId;
    if (!wid) return;

    if (app.isTauri && app.api.getDesktopSettings) {
      try {
        const snap = await app.api.getDesktopSettings(wid);
        watchFolder = snap.watch_folder ?? '';
        autoExportBib = snap.auto_export_bib ?? '';
        obsidianVault = snap.obsidian_vault ?? '';
        syncServerUrl = snap.sync_server_url ?? '';
        syncConfigured = snap.sync_configured;
        if (app.api.getSyncStatus) {
          app.syncStatus = await app.api.getSyncStatus(wid);
        }
      } catch (err) {
        app.notify(err instanceof Error ? err.message : 'Failed to load desktop settings', 'error');
      }
      await loadPluginData();
      return;
    }

    await Promise.all([refreshApiKeys(), refreshMembers(), loadPluginData()]);
  }

  async function loadPluginData() {
    if (app.isTauri && app.api.getPluginInstallStatus) {
      try {
        pluginStatus = await app.api.getPluginInstallStatus();
      } catch (err) {
        app.notify(err instanceof Error ? err.message : 'Failed to read plugin status', 'error');
      }
    }
    if (!googleDocsBundle && app.api.getGoogleDocsBundle) {
      try {
        googleDocsBundle = await app.api.getGoogleDocsBundle();
      } catch (err) {
        app.notify(
          err instanceof Error ? err.message : 'Failed to load Google Docs script bundle',
          'error'
        );
      }
    }
  }

  async function handleInstallWord() {
    if (!app.api.installWordPlugin) return;
    pluginsBusy = true;
    try {
      const origin = wordServerOrigin.trim() || null;
      const res = await app.api.installWordPlugin(origin);
      wordResult = res;
      if (app.api.getPluginInstallStatus) {
        pluginStatus = await app.api.getPluginInstallStatus();
      }
      app.notify(res.message, res.ok ? 'success' : 'error');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Word add-in install failed', 'error');
    } finally {
      pluginsBusy = false;
    }
  }

  async function handleUninstallWord() {
    if (!app.api.uninstallWordPlugin) return;
    pluginsBusy = true;
    try {
      const res = await app.api.uninstallWordPlugin();
      wordResult = res;
      if (app.api.getPluginInstallStatus) {
        pluginStatus = await app.api.getPluginInstallStatus();
      }
      app.notify(res.message, 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Word add-in uninstall failed', 'error');
    } finally {
      pluginsBusy = false;
    }
  }

  async function handleInstallLibreOffice() {
    if (!app.api.installLibreOfficePlugin) return;
    pluginsBusy = true;
    try {
      const res = await app.api.installLibreOfficePlugin();
      loResult = res;
      if (app.api.getPluginInstallStatus) {
        pluginStatus = await app.api.getPluginInstallStatus();
      }
      app.notify(res.message, res.ok ? 'success' : 'error');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'LibreOffice install failed', 'error');
    } finally {
      pluginsBusy = false;
    }
  }

  async function handleCopyGoogleDocsFile(key: 'code_gs' | 'sidebar_html' | 'appsscript_json', label: string) {
    if (!googleDocsBundle && app.api.getGoogleDocsBundle) {
      googleDocsBundle = await app.api.getGoogleDocsBundle();
    }
    if (!googleDocsBundle) return;
    await copyToClipboard(googleDocsBundle[key]);
    copiedPluginFile = key;
    app.notify(`Copied ${label} to clipboard`, 'success');
    setTimeout(() => {
      if (copiedPluginFile === key) copiedPluginFile = null;
    }, 2000);
  }

  function wordManifestHref(): string {
    if (app.api.getWordManifestDownloadUrl) {
      return app.api.getWordManifestDownloadUrl(app.isTauri ? wordServerOrigin : null);
    }
    return app.isTauri
      ? 'http://127.0.0.1:23119/word-addin/manifest.xml'
      : '/word-addin/manifest.xml';
  }

  function libreOfficeOxtHref(): string {
    if (app.api.getLibreOfficeOxtDownloadUrl) {
      return app.api.getLibreOfficeOxtDownloadUrl();
    }
    return app.isTauri
      ? 'http://127.0.0.1:23119/plugins/sitasia-writer.oxt'
      : '/api/v1/plugins/libreoffice/sitasia-writer.oxt';
  }

  function wordTaskPaneHref(): string {
    const customOrigin = app.isTauri ? wordServerOrigin.trim().replace(/\/+$/, '') : '';
    if (customOrigin) return `${customOrigin}/word-addin/index.html`;
    return app.isTauri
      ? 'http://127.0.0.1:23119/word-addin/index.html'
      : '/word-addin/index.html';
  }

  async function refreshApiKeys() {
    if (!app.api.listApiKeys) return;
    keysBusy = true;
    try {
      apiKeys = await app.api.listApiKeys();
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to load API keys', 'error');
    } finally {
      keysBusy = false;
    }
  }

  async function refreshMembers() {
    const wid = app.activeWorkspaceId;
    if (!wid || !app.api.listWorkspaceMembers) return;
    membersBusy = true;
    try {
      members = await app.api.listWorkspaceMembers(wid);
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to load members', 'error');
    } finally {
      membersBusy = false;
    }
  }

  async function handleCslFile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    if (!cslName.trim()) {
      cslName = file.name.replace(/\.csl$/i, '');
    }
    cslXml = await file.text();
    input.value = '';
  }

  async function handleUploadCsl(event: SubmitEvent) {
    event.preventDefault();
    const wid = app.activeWorkspaceId;
    if (!wid || !cslName.trim() || !cslXml.trim()) return;
    cslBusy = true;
    try {
      await app.api.uploadCustomStyle(wid, {
        name: cslName.trim(),
        csl_xml: cslXml
      });
      await app.refreshWorkspaceData();
      cslName = '';
      cslXml = '';
      app.notify('Custom CSL style uploaded', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Invalid CSL style XML', 'error');
    } finally {
      cslBusy = false;
    }
  }

  async function saveWatchFolder(clear = false) {
    const wid = app.activeWorkspaceId;
    if (!wid || !app.api.configureWatchFolder) return;
    desktopBusy = true;
    try {
      const val = clear ? null : watchFolder.trim() || null;
      await app.api.configureWatchFolder(wid, val);
      if (clear) watchFolder = '';
      app.notify(val ? 'Watch folder updated' : 'Watch folder disabled', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to update watch folder', 'error');
    } finally {
      desktopBusy = false;
    }
  }

  async function saveAutoExportBib(clear = false) {
    const wid = app.activeWorkspaceId;
    if (!wid || !app.api.configureAutoExportBib) return;
    desktopBusy = true;
    try {
      const val = clear ? null : autoExportBib.trim() || null;
      const count = await app.api.configureAutoExportBib(wid, val);
      if (clear) autoExportBib = '';
      app.notify(
        val ? `Exported ${count} references & enabled auto-export` : 'Auto-export .bib disabled',
        'success'
      );
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to configure auto-export', 'error');
    } finally {
      desktopBusy = false;
    }
  }

  async function handleExportObsidianVault() {
    const wid = app.activeWorkspaceId;
    if (!wid || !app.api.exportObsidianVault || !obsidianVault.trim()) return;
    desktopBusy = true;
    try {
      const count = await app.api.exportObsidianVault(wid, obsidianVault.trim());
      app.notify(`Exported ${count} Markdown notes to Obsidian vault`, 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to export Obsidian vault', 'error');
    } finally {
      desktopBusy = false;
    }
  }

  async function saveSyncConfig(event: SubmitEvent) {
    event.preventDefault();
    if (!app.api.configureSyncServer) return;
    if (!syncServerUrl.trim() || !syncToken.trim()) {
      app.notify('Enter both server URL and API token', 'error');
      return;
    }
    desktopBusy = true;
    try {
      await app.api.configureSyncServer(syncServerUrl.trim(), syncToken.trim());
      syncToken = '';
      syncConfigured = true;
      if (app.activeWorkspaceId && app.api.getSyncStatus) {
        app.syncStatus = await app.api.getSyncStatus(app.activeWorkspaceId);
      }
      app.notify('Sync server saved', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to save sync config', 'error');
    } finally {
      desktopBusy = false;
    }
  }

  async function handleCreateApiKey(event: SubmitEvent) {
    event.preventDefault();
    if (!app.api.createApiKey || !apiKeyName.trim()) return;
    keysBusy = true;
    try {
      const days = apiKeyExpiryDays.trim() ? Number.parseInt(apiKeyExpiryDays, 10) : undefined;
      const res = await app.api.createApiKey(apiKeyName.trim(), days);
      newlyCreatedKey = res.api_key;
      apiKeyName = '';
      apiKeyExpiryDays = '';
      await refreshApiKeys();
      app.notify('API key created — copy it now', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to create API key', 'error');
    } finally {
      keysBusy = false;
    }
  }

  async function handleDeleteApiKey(id: string) {
    if (!app.api.deleteApiKey) return;
    try {
      await app.api.deleteApiKey(id);
      apiKeys = apiKeys.filter((k) => k.id !== id);
      app.notify('API key revoked', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to revoke API key', 'error');
    }
  }

  async function handleInviteMember(event: SubmitEvent) {
    event.preventDefault();
    const wid = app.activeWorkspaceId;
    if (!wid || !app.api.addWorkspaceMember || !inviteEmail.trim()) return;
    membersBusy = true;
    try {
      await app.api.addWorkspaceMember(wid, inviteEmail.trim(), inviteRole);
      inviteEmail = '';
      await refreshMembers();
      app.notify('Workspace member updated', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to add member', 'error');
    } finally {
      membersBusy = false;
    }
  }

  async function handleRemoveMember(userId: string) {
    const wid = app.activeWorkspaceId;
    if (!wid || !app.api.removeWorkspaceMember) return;
    try {
      await app.api.removeWorkspaceMember(wid, userId);
      members = members.filter((m) => m.user_id !== userId);
      app.notify('Member removed', 'success');
    } catch (err) {
      app.notify(err instanceof Error ? err.message : 'Failed to remove member', 'error');
    }
  }

  function close() {
    app.settingsOpen = false;
    newlyCreatedKey = null;
  }
</script>

{#if app.settingsOpen}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-black/45 px-4 backdrop-blur-[1px]">
    <button type="button" aria-label="Close settings" class="fixed inset-0 cursor-default" onclick={close}></button>
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Sitasia settings"
      class="relative z-10 flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-2xl"
    >
      <div class="flex items-center justify-between border-b border-[var(--border)] px-5 py-3.5">
        <div class="flex items-center gap-2">
          <Sliders class="h-4 w-4 text-[var(--accent)]" />
          <h2 class="text-sm font-semibold text-[var(--text-primary)]">{app.t('settings.title')}</h2>
        </div>
        <button type="button" aria-label="Close" class="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-hover)]" onclick={close}>
          <X class="h-4 w-4" />
        </button>
      </div>

      <div class="flex gap-1 border-b border-[var(--border)] bg-[var(--bg-canvas)] px-4 pt-2" role="tablist">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'general'}
          class="rounded-t-md border-b-2 px-3 py-2 text-xs font-medium transition-colors {activeTab === 'general'
            ? 'border-[var(--accent)] text-[var(--accent)]'
            : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (activeTab = 'general')}
        >
          {app.t('settings.tabGeneral')} &amp; CSL
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'ai'}
          class="rounded-t-md border-b-2 px-3 py-2 text-xs font-medium transition-colors {activeTab === 'ai'
            ? 'border-[var(--accent)] text-[var(--accent)]'
            : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => (activeTab = 'ai')}
        >
          {app.t('settings.tabAi')}
        </button>

        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'plugins'}
          class="rounded-t-md border-b-2 px-3 py-2 text-xs font-medium transition-colors {activeTab === 'plugins'
            ? 'border-[var(--accent)] text-[var(--accent)]'
            : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
          onclick={() => {
            activeTab = 'plugins';
            void loadPluginData();
          }}
        >
          {app.t('settings.tabPlugins')}
        </button>

        {#if app.isTauri}
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'desktop'}
            class="rounded-t-md border-b-2 px-3 py-2 text-xs font-medium transition-colors {activeTab === 'desktop'
              ? 'border-[var(--accent)] text-[var(--accent)]'
              : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
            onclick={() => (activeTab = 'desktop')}
          >
            {app.t('settings.tabDesktop')}
          </button>
        {:else}
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'api-keys'}
            class="rounded-t-md border-b-2 px-3 py-2 text-xs font-medium transition-colors {activeTab === 'api-keys'
              ? 'border-[var(--accent)] text-[var(--accent)]'
              : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
            onclick={() => (activeTab = 'api-keys')}
          >
            {app.t('settings.tabApiKeys')}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'members'}
            class="rounded-t-md border-b-2 px-3 py-2 text-xs font-medium transition-colors {activeTab === 'members'
              ? 'border-[var(--accent)] text-[var(--accent)]'
              : 'border-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)]'}"
            onclick={() => (activeTab = 'members')}
          >
            {app.t('settings.tabMembers')}
          </button>
        {/if}
      </div>

      <div class="flex-1 overflow-y-auto p-5 text-xs">
        {#if activeTab === 'general'}
          <div class="space-y-5">
            <div class="grid gap-4 sm:grid-cols-2">
              <div>
                <label for="cfg-theme" class="mb-1 block font-medium text-[var(--text-secondary)]">{app.t('settings.appearance')}</label>
                <SearchableSelect
                  id="cfg-theme"
                  ariaLabel="Appearance theme"
                  value={app.theme}
                  options={[
                    { value: 'light', label: app.t('settings.lightMode') },
                    { value: 'dark', label: app.t('settings.darkMode') }
                  ]}
                  searchPlaceholder="Search theme…"
                  onchange={(v) => app.setTheme(v as 'light' | 'dark')}
                />
              </div>
              <div>
                <label for="cfg-lang" class="mb-1 block font-medium text-[var(--text-secondary)]">{app.t('settings.language')}</label>
                <SearchableSelect
                  id="cfg-lang"
                  ariaLabel="Interface language"
                  value={app.language}
                  options={LANGUAGE_OPTIONS.map((o) => ({ value: o.value, label: o.label }))}
                  searchPlaceholder="Search language…"
                  onchange={(v) => app.setLanguage(v as Language)}
                />
              </div>
            </div>

            <div>
              <label for="cfg-style" class="mb-1 block font-medium text-[var(--text-secondary)]">{app.t('settings.defaultStyle')}</label>
              <SearchableSelect
                id="cfg-style"
                ariaLabel="Default citation style"
                value={app.defaultCitationStyle}
                options={app.citationStyles.map((s) => ({
                  value: s.id,
                  label: `${s.name}${s.custom ? ' (custom)' : ''}`
                }))}
                searchPlaceholder="Search citation style…"
                onchange={(v) => app.setDefaultCitationStyle(v)}
              />
            </div>

            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4 space-y-2.5">
              <div>
                <h3 class="font-semibold text-[var(--text-primary)]">{app.t('settings.colorTheme')}</h3>
                <p class="mt-0.5 text-[var(--text-muted)]">
                  {app.t('settings.colorThemeDesc')}
                </p>
              </div>
              <div class="grid grid-cols-2 gap-2 sm:grid-cols-3">
                {#each COLOR_THEME_OPTIONS as preset (preset.id)}
                  <button
                    type="button"
                    onclick={() => app.setColorTheme(preset.id as ColorTheme)}
                    class="flex items-center gap-2.5 rounded-lg border px-2.5 py-2 text-left transition-colors {app.colorTheme === preset.id
                      ? 'border-[var(--accent)] bg-[var(--accent-soft)]'
                      : 'border-[var(--border)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-hover)]'}"
                  >
                    <span class="relative flex h-6 w-6 shrink-0 overflow-hidden rounded-full ring-1 ring-black/10 dark:ring-white/15">
                      <span
                        class="h-full w-1/2"
                        style={`background-color: ${app.theme === 'dark' ? preset.swatchDark : preset.swatch};`}
                      ></span>
                      <span
                        class="h-full w-1/2"
                        style={`background-color: ${preset.secondary};`}
                      ></span>
                    </span>
                    <span class="min-w-0 flex-1">
                      <span class="block truncate font-medium text-[var(--text-primary)]">{preset.label}</span>
                      <span class="block truncate text-[10px] text-[var(--text-muted)]">{preset.description}</span>
                    </span>
                  </button>
                {/each}
              </div>
            </div>

            <!-- App Updates (Desktop & Web realtime GitHub Releases check) -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h3 class="font-semibold text-[var(--text-primary)]">{app.t('settings.updatesTitle')}</h3>
                  <p class="mt-0.5 text-[var(--text-muted)]">
                    Current version: <code class="font-mono text-[var(--text-primary)]">v{app.availableUpdate?.current_version ?? '0.5.1'}</code>
                    {#if app.availableUpdate?.update_available}
                      · <strong class="text-[var(--accent)]">v{app.availableUpdate.latest_version} available</strong>
                    {:else if app.availableUpdate}
                      · Up to date
                    {/if}
                  </p>
                </div>
                <button
                  type="button"
                  disabled={app.checkingUpdates || !app.isOnline}
                  title={app.isOnline ? 'Check GitHub Releases in realtime' : 'Offline — update check unavailable'}
                  class="flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-60"
                  onclick={() => app.checkForUpdates(false)}
                >
                  <RefreshCw class="h-3.5 w-3.5 {app.checkingUpdates ? 'animate-spin' : ''}" />
                  {app.checkingUpdates ? app.t('settings.checkingUpdates') : app.t('settings.checkUpdates')}
                </button>
              </div>
              {#if app.availableUpdate?.update_available}
                <div class="mt-3 space-y-2 border-t border-[var(--border)] pt-3">
                  {#if app.availableUpdate.release_notes}
                    <p class="whitespace-pre-line text-[11px] leading-relaxed text-[var(--text-secondary)]">
                      {app.availableUpdate.release_notes}
                    </p>
                  {/if}
                  <a
                    href={app.availableUpdate.download_url || app.availableUpdate.release_url}
                    target="_blank"
                    rel="noopener noreferrer"
                    class="inline-flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
                  >
                    Download {app.availableUpdate.asset_name || `v${app.availableUpdate.latest_version}`}
                  </a>
                </div>
              {/if}
            </div>

            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4 space-y-3">
              <div>
                <h3 class="font-semibold text-[var(--text-primary)]">Citation Key &amp; PDF Naming</h3>
                <p class="mt-0.5 text-[var(--text-muted)]">
                  Customize Better BibTeX-style citation keys and automatic PDF filenames using tokens.
                </p>
              </div>

              <div class="space-y-1.5">
                <label for="cfg-key-preset" class="block font-medium text-[var(--text-secondary)]">
                  Citation key template
                </label>
                <div class="grid gap-2 sm:grid-cols-2">
                  <SearchableSelect
                    id="cfg-key-preset"
                    ariaLabel="Citation key preset"
                    value={CITATION_KEY_PRESETS.some((p) => p.template === app.citationKeyTemplate) ? app.citationKeyTemplate : ''}
                    options={[
                      { value: '', label: 'Custom template' },
                      ...CITATION_KEY_PRESETS.map((preset) => ({
                        value: preset.template,
                        label: preset.label
                      }))
                    ]}
                    searchPlaceholder="Search preset…"
                    onchange={(v) => {
                      if (v) app.setCitationKeyTemplate(v);
                    }}
                  />
                  <input
                    id="cfg-key-tpl"
                    type="text"
                    aria-label="Custom citation key template"
                    value={app.citationKeyTemplate}
                    oninput={(e) => app.setCitationKeyTemplate((e.currentTarget as HTMLInputElement).value)}
                    class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </div>
                <p class="text-[11px] text-[var(--text-muted)]">
                  Tokens: <code>[auth]</code>, <code>[auth:lower]</code>, <code>[auth:upper]</code>, <code>[auth2]</code>, <code>[year]</code>, <code>[shorttitle]</code>, <code>[venue]</code>
                  · Preview: <code class="font-semibold text-[var(--accent)]">{citationKeyPreview}</code>
                </p>
              </div>

              <div class="space-y-1.5 border-t border-[var(--border)] pt-3">
                <label class="flex items-center gap-2 font-medium text-[var(--text-primary)]">
                  <input
                    type="checkbox"
                    checked={app.autoRenamePdf}
                    onchange={(e) => app.setAutoRenamePdf((e.currentTarget as HTMLInputElement).checked)}
                    class="h-3.5 w-3.5 accent-[var(--accent)]"
                  />
                  Auto-rename attached PDFs on upload
                </label>
                <div class="grid gap-2 sm:grid-cols-2">
                  <SearchableSelect
                    ariaLabel="PDF filename preset"
                    value={PDF_FILENAME_PRESETS.some((p) => p.template === app.pdfFilenameTemplate) ? app.pdfFilenameTemplate : ''}
                    options={[
                      { value: '', label: 'Custom template' },
                      ...PDF_FILENAME_PRESETS.map((preset) => ({
                        value: preset.template,
                        label: preset.label
                      }))
                    ]}
                    searchPlaceholder="Search preset…"
                    onchange={(v) => {
                      if (v) app.setPdfFilenameTemplate(v);
                    }}
                  />
                  <input
                    type="text"
                    aria-label="Custom PDF filename template"
                    value={app.pdfFilenameTemplate}
                    oninput={(e) => app.setPdfFilenameTemplate((e.currentTarget as HTMLInputElement).value)}
                    class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </div>
                <p class="text-[11px] text-[var(--text-muted)]">
                  Tokens: <code>{'{year}'}</code>, <code>{'{author}'}</code>, <code>{'{shorttitle}'}</code>, <code>{'{title}'}</code>, <code>{'{venue}'}</code>
                  · Preview: <code class="font-semibold text-[var(--accent)]">{pdfFilenamePreview}</code>
                </p>
              </div>
            </div>

            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <div class="mb-2 flex items-center justify-between">
                <h3 class="font-semibold text-[var(--text-primary)]">Upload custom CSL style (.csl)</h3>
                <input bind:this={cslFileEl} type="file" accept=".csl,.xml" class="hidden" onchange={handleCslFile} />
                <button
                  type="button"
                  class="flex items-center gap-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                  onclick={() => cslFileEl?.click()}
                >
                  <Upload class="h-3.5 w-3.5" />
                  Load .csl file
                </button>
              </div>
              <form onsubmit={handleUploadCsl} class="space-y-2.5">
                <input
                  type="text"
                  required
                  bind:value={cslName}
                  placeholder="Style name (e.g. Jurnal Informatika Indonesia)"
                  class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <textarea
                  rows="4"
                  required
                  bind:value={cslXml}
                  placeholder="<style xmlns=&quot;http://purl.org/net/xbiblio/csl&quot;>...</style>"
                  class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-2 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                ></textarea>
                <div class="flex justify-end">
                  <button
                    type="submit"
                    disabled={cslBusy}
                    class="rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
                  >
                    {cslBusy ? 'Uploading...' : 'Save style'}
                  </button>
                </div>
              </form>
            </div>

            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4 space-y-2">
              <div>
                <h3 class="font-semibold text-[var(--text-primary)]">Discovery &amp; Semantic Scholar API Key (Optional)</h3>
                <p class="mt-0.5 text-[var(--text-muted)]">
                  Increases Semantic Scholar rate limits in the <strong>Discover</strong> tab. Stored only locally on this device.
                </p>
              </div>
              <input
                type="password"
                autocomplete="off"
                aria-label="Semantic Scholar API Key"
                value={app.semanticScholarApiKey}
                oninput={(e) => app.setSemanticScholarApiKey((e.currentTarget as HTMLInputElement).value)}
                placeholder="Paste your Semantic Scholar API key (optional)"
                class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
            </div>
          </div>

        {:else if activeTab === 'ai'}
          <form onsubmit={saveAiPreferences} class="space-y-4">
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4 space-y-3">
              <div>
                <h3 class="font-semibold text-[var(--text-primary)]">Private AI Research Assistant (Local Ollama / BYOK)</h3>
                <p class="mt-0.5 text-[var(--text-muted)]">
                  Connect to a 100% offline local Ollama server or supply your own API key (BYOK). Keys are stored only in this browser/desktop app.
                </p>
              </div>

              <div>
                <label for="ai-provider" class="mb-1 block font-medium text-[var(--text-secondary)]">Provider</label>
                <SearchableSelect
                  id="ai-provider"
                  ariaLabel="AI Provider"
                  value={aiProvider}
                  options={[
                    { value: 'ollama', label: 'Ollama (Local Offline)' },
                    { value: 'openai_compatible', label: 'OpenAI-Compatible (OpenAI / LM Studio / vLLM)' },
                    { value: 'gemini', label: 'Google Gemini (BYOK)' },
                    { value: 'custom', label: 'Custom Provider (OpenRouter / DeepSeek / Groq / Self-Hosted)' }
                  ]}
                  searchPlaceholder="Search provider…"
                  onchange={(v) => {
                    aiProvider = v as AiProvider;
                    if (aiProvider === 'ollama') {
                      aiBaseUrl = 'http://127.0.0.1:11434';
                      aiModel = 'llama3.2';
                      aiEmbeddingModel = 'nomic-embed-text';
                    } else if (aiProvider === 'gemini') {
                      aiBaseUrl = 'https://generativelanguage.googleapis.com';
                      aiModel = 'gemini-2.0-flash';
                      aiEmbeddingModel = 'text-embedding-004';
                    } else if (aiProvider === 'openai_compatible') {
                      aiBaseUrl = 'https://api.openai.com';
                      aiModel = 'gpt-4o-mini';
                      aiEmbeddingModel = 'text-embedding-3-small';
                    }
                  }}
                />
              </div>

              {#if aiProvider === 'custom'}
                <div class="space-y-3 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-3">
                  <div class="flex flex-wrap items-center gap-1.5">
                    <span class="text-[10.5px] font-medium text-[var(--text-muted)]">Presets:</span>
                    {#each CUSTOM_AI_PRESETS as preset (preset.label)}
                      <button
                        type="button"
                        onclick={() => {
                          aiProviderName = preset.name;
                          aiBaseUrl = preset.baseUrl;
                          aiModel = preset.model;
                          aiEmbeddingModel = preset.embed;
                          aiChatPath = preset.chatPath;
                          aiEmbeddingsPath = preset.embedPath;
                        }}
                        class="rounded border border-[var(--border)] bg-[var(--bg-canvas)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--text-secondary)] hover:border-[var(--accent)] hover:text-[var(--accent-text)]"
                      >
                        {preset.label}
                      </button>
                    {/each}
                  </div>

                  <div class="grid gap-2.5 sm:grid-cols-2">
                    <div>
                      <label for="ai-provider-name" class="mb-1 block font-medium text-[var(--text-secondary)]">Provider name</label>
                      <input
                        id="ai-provider-name"
                        type="text"
                        bind:value={aiProviderName}
                        placeholder="e.g. OpenRouter, DeepSeek, Kampus AI"
                        class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                      />
                    </div>
                    <div>
                      <label for="ai-auth-header" class="mb-1 block font-medium text-[var(--text-secondary)]">Auth header (optional)</label>
                      <input
                        id="ai-auth-header"
                        type="text"
                        bind:value={aiApiKeyHeader}
                        placeholder="Default: Authorization: Bearer"
                        class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                      />
                    </div>
                    <div>
                      <label for="ai-chat-path" class="mb-1 block font-medium text-[var(--text-secondary)]">Chat path (optional)</label>
                      <input
                        id="ai-chat-path"
                        type="text"
                        bind:value={aiChatPath}
                        placeholder="/v1/chat/completions"
                        class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                      />
                    </div>
                    <div>
                      <label for="ai-embed-path" class="mb-1 block font-medium text-[var(--text-secondary)]">Embeddings path (optional)</label>
                      <input
                        id="ai-embed-path"
                        type="text"
                        bind:value={aiEmbeddingsPath}
                        placeholder="/v1/embeddings"
                        class="box-border h-[34px] w-full rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                      />
                    </div>
                  </div>
                </div>
              {/if}

              <div class="grid gap-3 sm:grid-cols-2">
                <div>
                  <label for="ai-base-url" class="mb-1 block font-medium text-[var(--text-secondary)]">Endpoint URL</label>
                  <input
                    id="ai-base-url"
                    type="url"
                    required
                    bind:value={aiBaseUrl}
                    placeholder="http://127.0.0.1:11434"
                    class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </div>
                <div>
                  <label for="ai-model" class="mb-1 block font-medium text-[var(--text-secondary)]">Model name</label>
                  <input
                    id="ai-model"
                    type="text"
                    required
                    bind:value={aiModel}
                    placeholder="llama3.2"
                    class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </div>
              </div>

              <div>
                <label for="ai-embed-model" class="mb-1 block font-medium text-[var(--text-secondary)]">Embedding model (for Semantic Vector Search)</label>
                <input
                  id="ai-embed-model"
                  type="text"
                  bind:value={aiEmbeddingModel}
                  placeholder="nomic-embed-text"
                  class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
              </div>

              {#if aiProvider !== 'ollama'}
                <div>
                  <label for="ai-key" class="mb-1 block font-medium text-[var(--text-secondary)]">API Key (BYOK)</label>
                  <input
                    id="ai-key"
                    type="password"
                    autocomplete="off"
                    bind:value={aiApiKey}
                    placeholder={aiProvider === 'gemini' ? 'AIza...' : 'sk-...'}
                    class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </div>
              {/if}

              <div class="flex justify-end">
                <button
                  type="submit"
                  class="rounded-md bg-[var(--accent)] px-3.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
                >
                  Save AI Settings
                </button>
              </div>
            </div>
          </form>

        {:else if activeTab === 'plugins'}
          <div class="space-y-4">
            <div class="flex items-start gap-2 text-[var(--text-muted)]">
              <Puzzle class="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent)]" />
              <p class="leading-relaxed">
                Sitasia now hosts the Word add-in task pane and packages the LibreOffice extension directly —
                no manual <code class="font-mono text-[var(--text-primary)]">http-server</code> required.
              </p>
            </div>

            <!-- Microsoft Word Add-in -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h3 class="font-semibold text-[var(--text-primary)]">Microsoft Word Add-in</h3>
                  <p class="mt-0.5 text-[var(--text-muted)]">
                    Hosted at <code class="font-mono text-[10.5px] text-[var(--text-primary)]">{wordTaskPaneHref()}</code>
                  </p>
                </div>
                {#if app.isTauri && pluginStatus}
                  <span
                    class="rounded-full px-2 py-0.5 text-[10.5px] font-medium {pluginStatus.word_installed
                      ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                      : 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]'}"
                  >
                    {pluginStatus.word_installed ? 'Installed' : 'Not installed'}
                  </span>
                {:else}
                  <span class="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-medium text-[var(--accent)]">
                    Built-in Hosting
                  </span>
                {/if}
              </div>

              {#if app.isTauri}
                <div class="mt-3">
                  <label for="word-server-origin" class="mb-1 block font-medium text-[var(--text-secondary)]">
                    Optional Self-Hosted HTTPS Server URL (leave blank for Local Bridge)
                  </label>
                  <input
                    id="word-server-origin"
                    type="url"
                    bind:value={wordServerOrigin}
                    placeholder={syncServerUrl || 'http://127.0.0.1:23119 (default Desktop Bridge)'}
                    class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                  />
                </div>
              {/if}

              <div class="mt-3 flex flex-wrap items-center gap-2">
                {#if app.isTauri}
                  <button
                    type="button"
                    disabled={pluginsBusy}
                    class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
                    onclick={handleInstallWord}
                  >
                    {#if pluginsBusy}
                      <Loader2 class="h-3.5 w-3.5 animate-spin" />
                    {:else}
                      <Puzzle class="h-3.5 w-3.5" />
                    {/if}
                    {pluginStatus?.word_installed ? 'Reinstall Word Add-in' : '1-Click Install Word Add-in'}
                  </button>
                  {#if pluginStatus?.word_installed}
                    <button
                      type="button"
                      disabled={pluginsBusy}
                      class="rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
                      onclick={handleUninstallWord}
                    >
                      Uninstall
                    </button>
                  {/if}
                {/if}
                <a
                  href={wordManifestHref()}
                  download="sitasia-word-manifest.xml"
                  class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                >
                  <Download class="h-3.5 w-3.5" />
                  Download manifest.xml
                </a>
                <a
                  href={wordTaskPaneHref()}
                  target="_blank"
                  rel="noopener noreferrer"
                  class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                >
                  <ExternalLink class="h-3.5 w-3.5" />
                  Open Task Pane
                </a>
              </div>

              {#if wordResult}
                <div class="mt-3 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-2.5 text-[11px] leading-relaxed">
                  <div class="font-medium text-[var(--text-primary)]">{wordResult.message}</div>
                  <div class="mt-1 text-[var(--text-secondary)]">{wordResult.next_step}</div>
                </div>
              {:else if app.isTauri && pluginStatus?.word_installed}
                <div class="mt-3 flex items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
                  <span class="truncate">{pluginStatus.word_manifest_path}</span>
                  <button
                    type="button"
                    aria-label="Copy Word manifest path"
                    class="shrink-0 rounded p-1 hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                    onclick={() => {
                      if (!pluginStatus) return;
                      void copyToClipboard(pluginStatus.word_manifest_path);
                      app.notify('Manifest path copied', 'success');
                    }}
                  >
                    <Copy class="h-3 w-3" />
                  </button>
                </div>
              {:else if !app.isTauri}
                <p class="mt-2.5 text-[11px] text-[var(--text-muted)]">
                  Download <code>manifest.xml</code> and upload it in Word (<strong>Insert → Add-ins → Upload My Add-in</strong>). Inside the task pane, switch mode to <strong>Sitasia Self-Hosted Server</strong> and paste an API key from the API Keys tab.
                </p>
              {/if}
            </div>

            <!-- LibreOffice Writer (.oxt) -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <div class="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <h3 class="font-semibold text-[var(--text-primary)]">LibreOffice Writer Extension (.oxt)</h3>
                  <p class="mt-0.5 text-[var(--text-muted)]">
                    Connects Writer directly to your Sitasia Desktop Local Bridge.
                  </p>
                </div>
                {#if app.isTauri && pluginStatus}
                  <span
                    class="rounded-full px-2 py-0.5 text-[10.5px] font-medium {pluginStatus.libreoffice_installed
                      ? 'bg-[var(--accent-soft)] text-[var(--accent)]'
                      : 'bg-[var(--bg-subtle)] text-[var(--text-secondary)]'}"
                  >
                    {#if pluginStatus.libreoffice_installed}
                      Installed
                    {:else if pluginStatus.libreoffice_unopkg_path}
                      unopkg ready
                    {:else}
                      Manual .oxt
                    {/if}
                  </span>
                {/if}
              </div>

              <div class="mt-3 flex flex-wrap items-center gap-2">
                {#if app.isTauri}
                  <button
                    type="button"
                    disabled={pluginsBusy}
                    class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
                    onclick={handleInstallLibreOffice}
                  >
                    {#if pluginsBusy}
                      <Loader2 class="h-3.5 w-3.5 animate-spin" />
                    {:else}
                      <Puzzle class="h-3.5 w-3.5" />
                    {/if}
                    1-Click Install to LibreOffice
                  </button>
                {/if}
                <a
                  href={libreOfficeOxtHref()}
                  download="sitasia-writer.oxt"
                  class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                >
                  <Download class="h-3.5 w-3.5" />
                  Download sitasia-writer.oxt
                </a>
              </div>

              {#if loResult}
                <div class="mt-3 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] p-2.5 text-[11px] leading-relaxed">
                  <div class="font-medium {loResult.ok ? 'text-[var(--text-primary)]' : 'text-[var(--danger)]'}">
                    {loResult.message}
                  </div>
                  <div class="mt-1 text-[var(--text-secondary)]">{loResult.next_step}</div>
                </div>
              {/if}
            </div>

            <!-- Google Docs Add-on (Apps Script) -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <h3 class="font-semibold text-[var(--text-primary)]">Google Docs Add-on (Apps Script)</h3>
              <p class="mt-1 text-[11px] leading-relaxed text-[var(--text-muted)]">
                1. Open your Google Doc → <strong>Extensions → Apps Script</strong>.
                2. Paste the three files below (enable <em>appsscript.json</em> under Project Settings).
                3. Reload the document and enter your Server URL + API key in <strong>Sitasia Cite</strong>.
              </p>
              <div class="mt-3 flex flex-wrap gap-2">
                <button
                  type="button"
                  class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                  onclick={() => handleCopyGoogleDocsFile('code_gs', 'Code.gs')}
                >
                  {#if copiedPluginFile === 'code_gs'}
                    <Check class="h-3.5 w-3.5 text-[var(--accent)]" />
                  {:else}
                    <Copy class="h-3.5 w-3.5" />
                  {/if}
                  Copy Code.gs
                </button>
                <button
                  type="button"
                  class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                  onclick={() => handleCopyGoogleDocsFile('sidebar_html', 'Sidebar.html')}
                >
                  {#if copiedPluginFile === 'sidebar_html'}
                    <Check class="h-3.5 w-3.5 text-[var(--accent)]" />
                  {:else}
                    <Copy class="h-3.5 w-3.5" />
                  {/if}
                  Copy Sidebar.html
                </button>
                <button
                  type="button"
                  class="inline-flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)]"
                  onclick={() => handleCopyGoogleDocsFile('appsscript_json', 'appsscript.json')}
                >
                  {#if copiedPluginFile === 'appsscript_json'}
                    <Check class="h-3.5 w-3.5 text-[var(--accent)]" />
                  {:else}
                    <Copy class="h-3.5 w-3.5" />
                  {/if}
                  Copy appsscript.json
                </button>
              </div>
            </div>
          </div>

        {:else if activeTab === 'desktop' && app.isTauri}
          <div class="space-y-5">
            <!-- Watch Folder -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <div class="mb-2 flex items-center gap-2">
                <FolderOpen class="h-4 w-4 text-[var(--accent)]" />
                <h3 class="font-semibold text-[var(--text-primary)]">Watch Folder (PDF Auto-Import)</h3>
              </div>
              <p class="mb-2.5 text-[var(--text-muted)]">
                New PDF files dropped into this directory are hashed (SHA-256), deduplicated, and indexed automatically.
              </p>
              <div class="flex flex-wrap gap-2">
                <input
                  type="text"
                  bind:value={watchFolder}
                  placeholder="/Users/you/Downloads/Papers"
                  class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <button
                  type="button"
                  disabled={desktopBusy}
                  class="rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
                  onclick={() => saveWatchFolder(false)}
                >
                  Save
                </button>
                {#if watchFolder}
                  <button
                    type="button"
                    disabled={desktopBusy}
                    class="rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    onclick={() => saveWatchFolder(true)}
                  >
                    Disable
                  </button>
                {/if}
              </div>
            </div>

            <!-- Auto-Export .bib -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <h3 class="mb-1 font-semibold text-[var(--text-primary)]">Auto-Export BibTeX (.bib)</h3>
              <p class="mb-2.5 text-[var(--text-muted)]">
                Atomically keeps a local <code>.bib</code> file up to date whenever this workspace changes (ideal for LaTeX / Overleaf).
              </p>
              <div class="flex flex-wrap gap-2">
                <input
                  type="text"
                  bind:value={autoExportBib}
                  placeholder="/Users/you/Documents/thesis/references.bib"
                  class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <button
                  type="button"
                  disabled={desktopBusy}
                  class="rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
                  onclick={() => saveAutoExportBib(false)}
                >
                  Export &amp; Save
                </button>
                {#if autoExportBib}
                  <button
                    type="button"
                    disabled={desktopBusy}
                    class="rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    onclick={() => saveAutoExportBib(true)}
                  >
                    Disable
                  </button>
                {/if}
              </div>
            </div>

            <!-- Obsidian / Logseq Vault Export -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <h3 class="mb-1 font-semibold text-[var(--text-primary)]">Obsidian / Logseq Vault Export</h3>
              <p class="mb-2.5 text-[var(--text-muted)]">
                Exports every paper as a Markdown file (<code>citation_key.md</code>) with YAML frontmatter, PDF highlights, and preserved <code>[[wikilinks]]</code>.
              </p>
              <div class="flex flex-wrap gap-2">
                <input
                  type="text"
                  bind:value={obsidianVault}
                  placeholder="/Users/you/Obsidian/Literature"
                  class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <button
                  type="button"
                  disabled={desktopBusy || !obsidianVault.trim()}
                  class="rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
                  onclick={handleExportObsidianVault}
                >
                  Export Vault now
                </button>
              </div>
            </div>

            <!-- Self-Hosted Delta Sync -->
            <div class="rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] p-4">
              <div class="mb-2 flex items-center justify-between">
                <h3 class="font-semibold text-[var(--text-primary)]">Self-Hosted Delta Sync</h3>
                <button
                  type="button"
                  disabled={app.syncing || !syncConfigured}
                  class="flex items-center gap-1.5 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1 font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50"
                  onclick={() => app.triggerSync()}
                >
                  <RefreshCw class="h-3.5 w-3.5 {app.syncing ? 'animate-spin' : ''}" />
                  {app.syncing ? 'Syncing...' : 'Sync now'}
                </button>
              </div>
              <form onsubmit={saveSyncConfig} class="space-y-2.5">
                <input
                  type="url"
                  required
                  bind:value={syncServerUrl}
                  placeholder="https://sitasia.example.com"
                  class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <input
                  type="password"
                  required
                  bind:value={syncToken}
                  placeholder={syncConfigured ? 'Enter new API key (sit_...) to rotate' : 'API key (sit_...)'}
                  class="w-full rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <div class="flex items-center justify-between gap-2">
                  <span class="text-[11px] text-[var(--text-muted)]">
                    {#if app.syncStatus}
                      Rev {app.syncStatus.last_revision} · {app.syncStatus.pending_outbox} pending
                      {#if app.syncStatus.last_error}
                        <span class="text-[var(--danger)]">· {app.syncStatus.last_error}</span>
                      {/if}
                    {:else}
                      {syncConfigured ? 'Configured' : 'Not configured'}
                    {/if}
                  </span>
                  <button
                    type="submit"
                    disabled={desktopBusy}
                    class="rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
                  >
                    Save sync config
                  </button>
                </div>
              </form>
            </div>
          </div>

        {:else if activeTab === 'api-keys' && !app.isTauri}
          <div class="space-y-4">
            <p class="text-[var(--text-muted)]">
              Create personal API tokens (<code>sit_...</code>) for the Browser Connector or desktop sync client.
            </p>

            {#if newlyCreatedKey}
              <div class="rounded-lg border border-emerald-300 bg-emerald-50 p-3 dark:border-emerald-900/60 dark:bg-emerald-950/35">
                <div class="mb-1.5 flex items-center gap-1.5 font-semibold text-emerald-800 dark:text-emerald-300">
                  <Check class="h-3.5 w-3.5" />
                  Copy your new API key now — it will not be shown again
                </div>
                <div class="flex items-center gap-2">
                  <code class="min-w-0 flex-1 overflow-x-auto rounded bg-white px-2.5 py-1.5 font-mono text-[11px] text-slate-900 dark:bg-black/40 dark:text-slate-100">
                    {newlyCreatedKey}
                  </code>
                  <button
                    type="button"
                    class="flex items-center gap-1 rounded-md bg-[var(--accent)] px-2.5 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)]"
                    onclick={async () => {
                      if (newlyCreatedKey && (await copyToClipboard(newlyCreatedKey))) {
                        app.notify('API key copied', 'success');
                      }
                    }}
                  >
                    <Copy class="h-3.5 w-3.5" />
                    Copy
                  </button>
                </div>
              </div>
            {/if}

            <form onsubmit={handleCreateApiKey} class="flex flex-wrap gap-2">
              <input
                type="text"
                required
                bind:value={apiKeyName}
                placeholder="Token label (e.g. MacBook Connector)"
                class="min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <input
                type="number"
                min="1"
                max="3650"
                bind:value={apiKeyExpiryDays}
                placeholder="Days (optional)"
                class="w-28 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 py-1.5 tabular-nums text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <button
                type="submit"
                disabled={keysBusy}
                class="flex items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 py-1.5 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
              >
                <KeyRound class="h-3.5 w-3.5" />
                Create key
              </button>
            </form>

            {#if keysBusy && apiKeys.length === 0}
              <div class="flex items-center justify-center py-6 text-[var(--text-muted)]">
                <Loader2 class="mr-2 h-4 w-4 animate-spin" /> Loading API keys...
              </div>
            {:else if apiKeys.length === 0}
              <p class="rounded-lg border border-dashed border-[var(--border)] py-6 text-center text-[var(--text-muted)]">
                No API keys yet.
              </p>
            {:else}
              <div class="divide-y divide-[var(--border)] rounded-lg border border-[var(--border)]">
                {#each apiKeys as key (key.id)}
                  <div class="flex items-center justify-between gap-3 px-3.5 py-2.5">
                    <div class="min-w-0">
                      <div class="font-medium text-[var(--text-primary)]">{key.name}</div>
                      <div class="font-mono text-[10.5px] text-[var(--text-muted)]">
                        {key.key_prefix}… · Created {new Date(key.created_at).toLocaleDateString()}
                        {#if key.expires_at}
                          · Expires {new Date(key.expires_at).toLocaleDateString()}
                        {/if}
                      </div>
                    </div>
                    <button
                      type="button"
                      aria-label={`Revoke ${key.name}`}
                      class="rounded p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
                      onclick={() => handleDeleteApiKey(key.id)}
                    >
                      <Trash2 class="h-3.5 w-3.5" />
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

        {:else if activeTab === 'members' && !app.isTauri}
          <div class="space-y-4">
            <div class="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border)] bg-[var(--bg-canvas)] px-3.5 py-2.5">
              <div class="flex items-center gap-2 text-[var(--text-muted)]">
                <Users class="h-4 w-4 text-[var(--accent)]" />
                <span>Manage access for <strong class="text-[var(--text-primary)]">{app.activeWorkspace?.name}</strong></span>
              </div>
              <span class="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[10px] font-semibold uppercase text-[var(--accent-text)]">
                {app.activeWorkspace?.type ?? 'personal'}
              </span>
            </div>

            {#if app.activeWorkspace?.type !== 'group'}
              <form
                onsubmit={async (e) => {
                  e.preventDefault();
                  const name = newGroupName.trim();
                  if (!name) return;
                  await app.createWorkspace(name);
                  newGroupName = '';
                  await refreshMembers();
                }}
                class="flex flex-wrap items-center gap-2 rounded-lg border border-dashed border-[var(--border)] bg-[var(--bg-canvas)]/60 p-3"
              >
                <span class="w-full text-[11px] text-[var(--text-muted)]">
                  Create a shared <strong>Group Library</strong> to collaborate on papers, PDFs, and notes with teammates.
                </span>
                <input
                  type="text"
                  required
                  bind:value={newGroupName}
                  placeholder="New group name (e.g. Lab Jaringan Komputer)"
                  class="box-border h-[34px] min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <button
                  type="submit"
                  class="box-border h-[34px] rounded-md bg-[var(--accent)] px-3 font-medium text-white hover:bg-[var(--accent-hover)]"
                >
                  Create group
                </button>
              </form>
            {/if}

            <form onsubmit={handleInviteMember} class="flex flex-wrap items-center gap-2">
              <input
                type="email"
                required
                bind:value={inviteEmail}
                placeholder="colleague@university.edu"
                class="box-border h-[34px] min-w-0 flex-1 rounded-md border border-[var(--border)] bg-[var(--bg-canvas)] px-2.5 text-[var(--text-primary)] focus:border-[var(--accent)] focus:outline-none"
              />
              <SearchableSelect
                ariaLabel="Member role"
                value={inviteRole}
                options={[
                  { value: 'viewer', label: 'Viewer' },
                  { value: 'editor', label: 'Editor' },
                  { value: 'owner', label: 'Owner' }
                ]}
                searchPlaceholder="Search role…"
                class="w-32"
                onchange={(v) => (inviteRole = v as WorkspaceRole)}
              />
              <button
                type="submit"
                disabled={membersBusy}
                class="box-border flex h-[34px] items-center gap-1.5 rounded-md bg-[var(--accent)] px-3 font-medium text-white hover:bg-[var(--accent-hover)] disabled:opacity-60"
              >
                <UserPlus class="h-3.5 w-3.5" />
                Add
              </button>
            </form>

            {#if membersBusy && members.length === 0}
              <div class="flex items-center justify-center py-6 text-[var(--text-muted)]">
                <Loader2 class="mr-2 h-4 w-4 animate-spin" /> Loading members...
              </div>
            {:else if members.length === 0}
              <p class="rounded-lg border border-dashed border-[var(--border)] py-6 text-center text-[var(--text-muted)]">
                No members loaded.
              </p>
            {:else}
              <div class="divide-y divide-[var(--border)] rounded-lg border border-[var(--border)]">
                {#each members as member (member.user_id)}
                  <div class="flex items-center justify-between gap-3 px-3.5 py-2.5">
                    <div class="min-w-0">
                      <div class="font-medium text-[var(--text-primary)]">{member.display_name}</div>
                      <div class="truncate text-[11px] text-[var(--text-muted)]">{member.email}</div>
                    </div>
                    <div class="flex shrink-0 items-center gap-2">
                      <span class="rounded bg-[var(--bg-subtle)] px-2 py-0.5 text-[10.5px] font-medium capitalize text-[var(--text-secondary)]">
                        {member.role}
                      </span>
                      {#if member.user_id !== app.activeWorkspace?.owner_id}
                        <button
                          type="button"
                          aria-label={`Remove ${member.display_name}`}
                          class="rounded p-1.5 text-[var(--text-muted)] hover:bg-[var(--bg-hover)] hover:text-[var(--danger)]"
                          onclick={() => handleRemoveMember(member.user_id)}
                        >
                          <Trash2 class="h-3.5 w-3.5" />
                        </button>
                      {/if}
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </div>
  </div>
{/if}
