<script lang="ts">
  import { onMount } from 'svelte';
  import { Loader2 } from 'lucide-svelte';
  import AboutModal from '$lib/components/AboutModal.svelte';
  import AddIdentifierModal from '$lib/components/AddIdentifierModal.svelte';
  import AuthScreen from '$lib/components/AuthScreen.svelte';
  import CitationGraphModal from '$lib/components/CitationGraphModal.svelte';
  import CitationModal from '$lib/components/CitationModal.svelte';
  import CommandPalette from '$lib/components/CommandPalette.svelte';
  import ImportExportModal from '$lib/components/ImportExportModal.svelte';
  import Inspector from '$lib/components/Inspector.svelte';
  import MyPublicationsView from '$lib/components/MyPublicationsView.svelte';
  import NewItemModal from '$lib/components/NewItemModal.svelte';
  import PaperDiscoveryView from '$lib/components/PaperDiscoveryView.svelte';
  import PdfReader from '$lib/components/PdfReader.svelte';
  import SettingsModal from '$lib/components/SettingsModal.svelte';
  import Sidebar from '$lib/components/Sidebar.svelte';
  import SlrMatrixView from '$lib/components/SlrMatrixView.svelte';
  import SmartCollectionModal from '$lib/components/SmartCollectionModal.svelte';
  import ToastHost from '$lib/components/ToastHost.svelte';
  import TopBar from '$lib/components/TopBar.svelte';
  import VirtualItemList from '$lib/components/VirtualItemList.svelte';
  import { app } from '$lib/stores/app.svelte';

  onMount(() => {
    void app.init();

    if (!app.isTauri) return;
    const handleExternalLinkClick = (event: MouseEvent) => {
      if (event.defaultPrevented) return;
      const target = event.target as HTMLElement | null;
      const anchor = target?.closest('a[href]') as HTMLAnchorElement | null;
      if (!anchor || anchor.hasAttribute('download')) return;
      const rawHref = anchor.getAttribute('href')?.trim() ?? '';
      if (!/^(https?:\/\/|mailto:)/i.test(rawHref)) return;
      event.preventDefault();
      event.stopPropagation();
      void app.openExternalUrl(rawHref);
    };
    window.addEventListener('click', handleExternalLinkClick, true);
    return () => {
      window.removeEventListener('click', handleExternalLinkClick, true);
    };
  });

  function handleWindowKeyDown(event: KeyboardEvent) {
    const mod = event.metaKey || event.ctrlKey;
    if (mod && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      app.commandPaletteOpen = !app.commandPaletteOpen;
      return;
    }
    if (mod && event.shiftKey && event.key.toLowerCase() === 'c') {
      const target = event.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      event.preventDefault();
      void app.quickCopyCitation();
      return;
    }
    if (event.key === 'Escape') {
      app.mobileSidebarOpen = false;
      app.mobileInspectorOpen = false;
    }
  }
</script>

<svelte:window onkeydown={handleWindowKeyDown} />

{#if !app.authReady}
  <div class="flex h-full w-full items-center justify-center bg-[var(--bg-canvas)] text-xs text-[var(--text-muted)]">
    <Loader2 class="mr-2 h-4 w-4 animate-spin text-[var(--accent)]" />
    Loading Sitasia...
  </div>
{:else if !app.isTauri && !app.user}
  <AuthScreen />
{:else}
  <div class="flex h-full w-full flex-col overflow-hidden bg-[var(--bg-canvas)]">
    <TopBar />

    <main class="relative flex min-h-0 flex-1 overflow-hidden">
      {#if app.activeTabId === 'library'}
        <Sidebar />
        {#if app.view === 'my-publications'}
          <MyPublicationsView />
        {:else}
          <VirtualItemList />
        {/if}
        <Inspector />
      {:else if app.activeTabId === 'discover'}
        <PaperDiscoveryView />
      {:else if app.activeTabId === 'slr'}
        <SlrMatrixView />
      {:else if app.activePdfTab}
        <PdfReader tab={app.activePdfTab} />
      {/if}
    </main>
  </div>

  <CommandPalette />
  <AddIdentifierModal />
  <NewItemModal />
  <ImportExportModal />
  <CitationModal />
  <CitationGraphModal />
  <SettingsModal />
  <SmartCollectionModal />
  <AboutModal />
{/if}

<ToastHost />
