<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { api } from "./lib/api";
  import { computeModifiedAfter, type DateFilter } from "./lib/format";
  import SearchBar from "./lib/components/SearchBar.svelte";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import ResultsPane from "./lib/components/ResultsPane.svelte";
  import PreviewPane from "./lib/components/PreviewPane.svelte";
  import MobileCompanionModal from "./lib/components/modals/MobileCompanionModal.svelte";
  import CloudConnectModal, {
    type CloudProvider,
  } from "./lib/components/modals/CloudConnectModal.svelte";
  import ImapConnectModal from "./lib/components/modals/ImapConnectModal.svelte";
  import SftpConnectModal from "./lib/components/modals/SftpConnectModal.svelte";
  import type {
    SourceInfo,
    SourceKind,
    FolderRecord,
    DocumentRecord,
    SearchHit,
    SearchMode,
    SearchQuery,
    SystemStatus,
    CompanionStatus,
  } from "./lib/types";

  const SEARCH_PAGE_SIZE = 50;
  const DOC_PAGE_SIZE = 100;

  let query = $state("");
  let fuzzy = $state(true);
  let searchMode = $state<SearchMode>("hybrid");
  let dateFilter = $state<DateFilter>("any");
  let sourceKindFilter = $state<SourceKind | "all">("all");
  let sources = $state<SourceInfo[]>([]);
  let folders = $state<FolderRecord[]>([]);
  let documents = $state<DocumentRecord[]>([]);
  let searchHits = $state<SearchHit[]>([]);
  let selectedSourceId = $state<string | null>(null);
  let selectedFolderId = $state<string | null>(null);
  let selectedExtension = $state<string | null>(null);
  let selectedDoc = $state<DocumentRecord | null>(null);
  let status = $state<SystemStatus | null>(null);
  let loading = $state(false);
  let darkMode = $state(false);
  let hasMore = $state(false);
  let loadingMore = $state(false);
  let retryingFailed = $state(false);
  let copied = $state(false);
  let errorMsg = $state<string | null>(null);

  let cloudModalProvider = $state<CloudProvider | null>(null);
  let showImapModal = $state(false);
  let showSftpModal = $state(false);
  let showMobileModal = $state(false);

  let companionStatus = $state<CompanionStatus>({
    running: false,
    url: null,
    token: null,
    qr_svg: null,
  });
  let companionBusy = $state(false);

  let searchInputEl = $state<HTMLInputElement | null>(null);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let unlistenSync: UnlistenFn | null = null;

  let isSearchMode = $derived(query.trim().length > 0);
  let anyModalOpen = $derived(
    Boolean(cloudModalProvider || showImapModal || showSftpModal || showMobileModal)
  );

  async function refreshAll() {
    errorMsg = null;
    try {
      const [st, srcList, folderList] = await Promise.all([
        api.getSystemStatus(),
        api.listSources(),
        api.listFolders(null),
      ]);
      status = st;
      sources = srcList;
      folders = folderList;
      await fetchResults();
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function fetchResults(append = false) {
    try {
      const trimmed = query.trim();
      if (trimmed.length > 0) {
        const offset = append ? searchHits.length : 0;
        const searchQuery: SearchQuery = {
          text: trimmed,
          filters: {
            source_ids: selectedSourceId ? [selectedSourceId] : [],
            source_kinds: sourceKindFilter === "all" ? [] : [sourceKindFilter],
            extensions: selectedExtension ? [selectedExtension] : [],
            modified_after: computeModifiedAfter(dateFilter),
            modified_before: null,
          },
          fuzzy,
          mode: searchMode,
          limit: SEARCH_PAGE_SIZE,
          offset,
        };
        const page = await api.searchDocuments(searchQuery);
        searchHits = append ? [...searchHits, ...page] : page;
        hasMore = page.length === SEARCH_PAGE_SIZE;
        if (selectedDoc) {
          selectedDoc =
            searchHits.find((h) => h.document.id === selectedDoc?.id)?.document ?? null;
        }
      } else {
        searchHits = [];
        const offset = append ? documents.length : 0;
        const page = await api.listDocuments({
          sourceId: selectedSourceId,
          sourceKind: sourceKindFilter === "all" ? null : sourceKindFilter,
          folderId: selectedFolderId,
          extension: selectedExtension,
          searchText: null,
          limit: DOC_PAGE_SIZE,
          offset,
        });
        documents = append ? [...documents, ...page] : page;
        hasMore = page.length === DOC_PAGE_SIZE;
        if (selectedDoc) {
          selectedDoc = documents.find((d) => d.id === selectedDoc?.id) ?? null;
        }
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleLoadMore() {
    if (loadingMore || !hasMore) return;
    loadingMore = true;
    try {
      await fetchResults(true);
    } finally {
      loadingMore = false;
    }
  }

  async function handleRetryFailed() {
    if (retryingFailed) return;
    retryingFailed = true;
    errorMsg = null;
    try {
      await api.retryFailedExtractions();
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      retryingFailed = false;
    }
  }

  function scheduleSearch() {
    if (searchTimer) clearTimeout(searchTimer);
    searchTimer = setTimeout(() => {
      fetchResults();
    }, 150);
  }

  async function handleAddLocalFolder() {
    errorMsg = null;
    try {
      const picked = await openDialog({
        directory: true,
        multiple: false,
        title: "Select a project folder to index",
      });
      if (!picked || Array.isArray(picked)) return;

      loading = true;
      const created = await api.addLocalSource(picked);
      selectedSourceId = created.id;
      selectedFolderId = null;
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  async function handleSourceConnected(created: SourceInfo) {
    cloudModalProvider = null;
    showImapModal = false;
    showSftpModal = false;
    selectedSourceId = created.id;
    selectedFolderId = null;
    await refreshAll();
  }

  async function handleSyncSource(sourceId: string) {
    loading = true;
    errorMsg = null;
    try {
      await api.syncSource(sourceId);
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  async function handleSyncAll() {
    loading = true;
    errorMsg = null;
    try {
      for (const src of sources) {
        await api.syncSource(src.id);
      }
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  async function handleRemoveSource(sourceId: string) {
    errorMsg = null;
    try {
      await api.removeSource(sourceId);
      if (selectedSourceId === sourceId) {
        selectedSourceId = null;
        selectedFolderId = null;
      }
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function toggleCompanionServer() {
    errorMsg = null;
    companionBusy = true;
    try {
      companionStatus = companionStatus.running
        ? await api.stopCompanion()
        : await api.startCompanion();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      companionBusy = false;
    }
  }

  async function handleOpenDoc(doc: DocumentRecord) {
    try {
      await api.openDocument(doc.id);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleRevealDoc(doc: DocumentRecord) {
    try {
      await revealItemInDir(doc.path);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleCopyPath(doc: DocumentRecord) {
    try {
      await navigator.clipboard.writeText(doc.path);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch (err) {
      errorMsg = String(err);
    }
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      searchInputEl?.focus();
      searchInputEl?.select();
      return;
    }

    if (e.key === "Escape") {
      if (cloudModalProvider) {
        cloudModalProvider = null;
      } else if (showImapModal) {
        showImapModal = false;
      } else if (showSftpModal) {
        showSftpModal = false;
      } else if (showMobileModal) {
        showMobileModal = false;
      } else if (query) {
        query = "";
        fetchResults();
      }
      return;
    }

    if (anyModalOpen) return;

    const visibleDocs = isSearchMode ? searchHits.map((h) => h.document) : documents;
    if (visibleDocs.length === 0) return;

    if (e.key === "ArrowDown") {
      e.preventDefault();
      const idx = selectedDoc ? visibleDocs.findIndex((d) => d.id === selectedDoc?.id) : -1;
      selectedDoc = visibleDocs[Math.min(idx + 1, visibleDocs.length - 1)];
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      const idx = selectedDoc ? visibleDocs.findIndex((d) => d.id === selectedDoc?.id) : 0;
      selectedDoc = visibleDocs[Math.max(idx - 1, 0)];
    }
  }

  function applyTheme(dark: boolean) {
    darkMode = dark;
    document.documentElement.classList.toggle("dark", dark);
    try {
      localStorage.setItem("unified-search-theme", dark ? "dark" : "light");
    } catch {
      // ignore storage errors
    }
  }

  function toggleTheme() {
    applyTheme(!darkMode);
  }

  onMount(async () => {
    try {
      const saved = localStorage.getItem("unified-search-theme");
      const prefersDark =
        saved === "dark" ||
        (saved === null && window.matchMedia("(prefers-color-scheme: dark)").matches);
      applyTheme(prefersDark);
    } catch {
      // ignore
    }
    window.addEventListener("keydown", handleKeydown);
    await refreshAll();
    try {
      companionStatus = await api.getCompanionStatus();
    } catch {
      // ignore on startup
    }
    unlistenSync = await listen<string>("sync-updated", () => {
      refreshAll();
    });
  });

  onDestroy(() => {
    window.removeEventListener("keydown", handleKeydown);
    if (searchTimer) clearTimeout(searchTimer);
    if (unlistenSync) unlistenSync();
  });
</script>

<div class="flex h-screen flex-col bg-slate-50 text-slate-900 dark:bg-slate-950 dark:text-slate-100">
  <SearchBar
    bind:query
    bind:dateFilter
    bind:searchMode
    bind:inputEl={searchInputEl}
    {selectedExtension}
    {sourceKindFilter}
    {fuzzy}
    {loading}
    {darkMode}
    {companionStatus}
    onQueryInput={scheduleSearch}
    onClearSearch={() => {
      query = "";
      fetchResults();
    }}
    onToggleExtension={(ext) => {
      selectedExtension = selectedExtension === ext ? null : ext;
      fetchResults();
    }}
    onDateFilterChange={() => fetchResults()}
    onSelectSourceKind={(kind) => {
      sourceKindFilter = kind;
      fetchResults();
    }}
    onSearchModeChange={() => {
      if (isSearchMode) fetchResults();
    }}
    onToggleFuzzy={() => {
      fuzzy = !fuzzy;
      if (isSearchMode) fetchResults();
    }}
    onSyncAll={handleSyncAll}
    onOpenMobileModal={() => (showMobileModal = true)}
    onToggleTheme={toggleTheme}
  />

  {#if errorMsg}
    <div class="flex items-center justify-between border-b border-amber-200 bg-amber-50 px-4 py-1.5 text-xs text-amber-800 dark:border-amber-900/70 dark:bg-amber-950/60 dark:text-amber-200">
      <span>{errorMsg}</span>
      <button type="button" onclick={() => (errorMsg = null)} class="font-medium underline">
        Dismiss
      </button>
    </div>
  {/if}

  <main class="grid flex-1 min-h-0 grid-cols-[260px_1fr_360px]">
    <Sidebar
      {sources}
      {folders}
      {selectedSourceId}
      {selectedFolderId}
      {loading}
      onAddLocalFolder={handleAddLocalFolder}
      onOpenCloudModal={(provider) => (cloudModalProvider = provider)}
      onOpenImapModal={() => (showImapModal = true)}
      onOpenSftpModal={() => (showSftpModal = true)}
      onSelectAllSources={() => {
        selectedSourceId = null;
        selectedFolderId = null;
        fetchResults();
      }}
      onSelectSource={(sourceId) => {
        selectedSourceId = sourceId;
        selectedFolderId = null;
        fetchResults();
      }}
      onSelectFolder={(sourceId, folderId) => {
        selectedSourceId = sourceId;
        selectedFolderId = folderId;
        fetchResults();
      }}
      onSyncSource={handleSyncSource}
      onRemoveSource={handleRemoveSource}
    />

    <ResultsPane
      {isSearchMode}
      {query}
      {searchHits}
      {documents}
      hasSources={sources.length > 0}
      selectedDocId={selectedDoc?.id ?? null}
      {hasMore}
      {loadingMore}
      onSelectDoc={(doc) => (selectedDoc = doc)}
      onLoadMore={handleLoadMore}
    />

    <PreviewPane
      {selectedDoc}
      {copied}
      onOpenDoc={handleOpenDoc}
      onCopyPath={handleCopyPath}
      onRevealDoc={handleRevealDoc}
    />
  </main>

  <footer class="flex items-center justify-between gap-4 border-t border-slate-200 bg-white px-4 py-1.5 text-xs text-slate-500 dark:border-slate-800 dark:bg-slate-900 dark:text-slate-400">
    <div class="flex flex-wrap items-center gap-2">
      {#if status}
        <span>
          Sources: <strong class="text-slate-700 dark:text-slate-200">{status.sources_count}</strong>
          &middot; Documents: <strong class="text-slate-700 dark:text-slate-200">{status.documents_count}</strong>
          &middot; Full-text indexed: <strong class="text-slate-700 dark:text-slate-200">{status.indexed_count}</strong>
        </span>
        {#if status.pending_count > 0}
          {@const doneCount = Math.max(0, status.documents_count - status.pending_count)}
          {@const pct = status.documents_count > 0 ? Math.round((doneCount / status.documents_count) * 100) : 0}
          <span class="inline-flex items-center gap-1.5 rounded-full bg-indigo-50 px-2 py-0.5 text-[11px] font-medium text-indigo-700 dark:bg-indigo-950/70 dark:text-indigo-300">
            <span class="h-1.5 w-16 overflow-hidden rounded-full bg-indigo-200 dark:bg-indigo-900">
              <span class="block h-full bg-indigo-600 transition-all dark:bg-indigo-400" style="width: {pct}%"></span>
            </span>
            Indexing… ({status.pending_count} left)
          </span>
        {/if}
        {#if status.failed_count > 0}
          <button
            type="button"
            onclick={handleRetryFailed}
            disabled={retryingFailed}
            class="rounded-full border border-red-200 bg-red-50 px-2 py-0.5 text-[11px] font-medium text-red-700 transition hover:bg-red-100 disabled:opacity-50 dark:border-red-900/70 dark:bg-red-950/60 dark:text-red-300 dark:hover:bg-red-900/60"
          >
            {retryingFailed ? "Retrying..." : `Retry failed (${status.failed_count})`}
          </button>
        {/if}
      {:else}
        Connecting to Rust backend...
      {/if}
    </div>
    <div class="shrink-0 text-slate-400 dark:text-slate-500">v0.4.2 &middot; OS Keyring &middot; iOS Companion Ready &middot; Hybrid Search</div>
  </footer>

  {#if showMobileModal}
    <MobileCompanionModal
      status={companionStatus}
      busy={companionBusy}
      onToggle={toggleCompanionServer}
      onClose={() => (showMobileModal = false)}
    />
  {/if}

  {#if cloudModalProvider}
    <CloudConnectModal
      provider={cloudModalProvider}
      onConnected={handleSourceConnected}
      onError={(msg) => (errorMsg = msg)}
      onClose={() => (cloudModalProvider = null)}
    />
  {/if}

  {#if showSftpModal}
    <SftpConnectModal
      onConnected={handleSourceConnected}
      onError={(msg) => (errorMsg = msg)}
      onClose={() => (showSftpModal = false)}
    />
  {/if}

  {#if showImapModal}
    <ImapConnectModal
      onConnected={handleSourceConnected}
      onError={(msg) => (errorMsg = msg)}
      onClose={() => (showImapModal = false)}
    />
  {/if}
</div>
