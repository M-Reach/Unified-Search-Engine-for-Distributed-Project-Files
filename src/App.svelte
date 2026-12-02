<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { openPath, openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
  import {
    Search,
    Folder,
    FolderPlus,
    Cloud,
    Mail,
    Server,
    Smartphone,
    FileText,
    RefreshCw,
    ExternalLink,
    Copy,
    FolderOpen,
    Trash2,
    Layers,
    Check,
    Sparkles,
    X,
  } from "lucide-svelte";
  import FolderTree from "./lib/FolderTree.svelte";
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
    SyncResultDto,
  } from "./lib/types";

  const QUICK_EXTENSIONS = ["pdf", "docx", "xlsx", "txt", "md"];
  type DateFilter = "any" | "7d" | "30d" | "year";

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
  let copied = $state(false);
  let errorMsg = $state<string | null>(null);
  let showBoxModal = $state(false);
  let boxAuthTab = $state<"oauth" | "token">("oauth");
  let boxClientId = $state("");
  let boxClientSecret = $state("");
  let boxDevToken = $state("");
  let boxSourceName = $state("");
  let boxConnecting = $state(false);
  let showImapModal = $state(false);
  let imapHost = $state("imap.gmail.com");
  let imapPort = $state(993);
  let imapUsername = $state("");
  let imapPassword = $state("");
  let imapMailbox = $state("INBOX");
  let imapMaxMessages = $state(100);
  let imapSourceName = $state("");
  let imapConnecting = $state(false);
  let showSftpModal = $state(false);
  let sftpHost = $state("");
  let sftpPort = $state(22);
  let sftpUsername = $state("");
  let sftpPassword = $state("");
  let sftpRemotePath = $state("/projects");
  let sftpSourceName = $state("");
  let sftpConnecting = $state(false);
  let cloudModalProvider = $state<"gdrive" | "onedrive" | null>(null);
  let cloudAuthTab = $state<"oauth" | "token">("oauth");
  let cloudClientId = $state("");
  let cloudClientSecret = $state("");
  let cloudAccessToken = $state("");
  let cloudSourceName = $state("");
  let cloudConnecting = $state(false);
  let showMobileModal = $state(false);
  let companionStatus = $state<CompanionStatus>({
    running: false,
    url: null,
    token: null,
    qr_svg: null,
  });
  let companionBusy = $state(false);
  let searchInputEl: HTMLInputElement | null = null;
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let unlistenSync: UnlistenFn | null = null;

  let isSearchMode = $derived(query.trim().length > 0);

  function formatBytes(bytes: number): string {
    if (bytes === 0) return "0 B";
    const units = ["B", "KB", "MB", "GB"];
    const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
    return `${(bytes / Math.pow(1024, i)).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
  }

  function formatDate(iso: string | null): string {
    if (!iso) return "—";
    const d = new Date(iso);
    return Number.isNaN(d.getTime())
      ? iso
      : d.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
  }

  function computeModifiedAfter(filter: DateFilter): string | null {
    const now = new Date();
    if (filter === "7d") {
      return new Date(now.getTime() - 7 * 86400 * 1000).toISOString();
    }
    if (filter === "30d") {
      return new Date(now.getTime() - 30 * 86400 * 1000).toISOString();
    }
    if (filter === "year") {
      return new Date(Date.UTC(now.getUTCFullYear(), 0, 1)).toISOString();
    }
    return null;
  }

  async function refreshAll() {
    errorMsg = null;
    try {
      const [st, srcList, folderList] = await Promise.all([
        invoke<SystemStatus>("get_system_status"),
        invoke<SourceInfo[]>("list_sources"),
        invoke<FolderRecord[]>("list_folders", { sourceId: null }),
      ]);
      status = st;
      sources = srcList;
      folders = folderList;
      await fetchResults();
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function fetchResults() {
    try {
      const trimmed = query.trim();
      if (trimmed.length > 0) {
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
          limit: 100,
          offset: 0,
        };
        searchHits = await invoke<SearchHit[]>("search_documents", { query: searchQuery });
        if (selectedDoc) {
          const updated = searchHits.find((h) => h.document.id === selectedDoc?.id)?.document ?? null;
          selectedDoc = updated;
        }
      } else {
        searchHits = [];
        documents = await invoke<DocumentRecord[]>("list_documents", {
          sourceId: selectedSourceId,
          sourceKind: sourceKindFilter === "all" ? null : sourceKindFilter,
          folderId: selectedFolderId,
          extension: selectedExtension,
          searchText: null,
          limit: 250,
        });
        if (selectedDoc) {
          const updated = documents.find((d) => d.id === selectedDoc?.id) ?? null;
          selectedDoc = updated;
        }
      }
    } catch (err) {
      errorMsg = String(err);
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
      const created = await invoke<SourceInfo>("add_local_source", {
        name: null,
        rootPath: picked,
      });
      selectedSourceId = created.id;
      selectedFolderId = null;
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  async function handleSyncSource(sourceId: string) {
    loading = true;
    errorMsg = null;
    try {
      await invoke<SyncResultDto>("sync_source", { sourceId });
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      loading = false;
    }
  }

  async function handleConnectBox() {
    errorMsg = null;
    boxConnecting = true;
    try {
      let created: SourceInfo;
      if (boxAuthTab === "oauth") {
        if (!boxClientId.trim() || !boxClientSecret.trim()) {
          errorMsg = "Please enter both Box Client ID and Client Secret.";
          boxConnecting = false;
          return;
        }
        created = await invoke<SourceInfo>("connect_box_oauth", {
          clientId: boxClientId.trim(),
          clientSecret: boxClientSecret.trim(),
          sourceName: boxSourceName.trim() || null,
        });
      } else {
        if (!boxDevToken.trim()) {
          errorMsg = "Please enter a Box Developer Token.";
          boxConnecting = false;
          return;
        }
        created = await invoke<SourceInfo>("connect_box_token", {
          accessToken: boxDevToken.trim(),
          sourceName: boxSourceName.trim() || null,
        });
      }
      showBoxModal = false;
      boxClientId = "";
      boxClientSecret = "";
      boxDevToken = "";
      boxSourceName = "";
      selectedSourceId = created.id;
      selectedFolderId = null;
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      boxConnecting = false;
    }
  }

  async function handleConnectImap() {
    errorMsg = null;
    if (!imapHost.trim() || !imapUsername.trim() || !imapPassword) {
      errorMsg = "Please enter IMAP host, username, and password.";
      return;
    }
    imapConnecting = true;
    try {
      const created = await invoke<SourceInfo>("connect_imap_source", {
        host: imapHost.trim(),
        port: Number(imapPort) || 993,
        username: imapUsername.trim(),
        password: imapPassword,
        mailbox: imapMailbox.trim() || "INBOX",
        maxMessages: Number(imapMaxMessages) || 100,
        sourceName: imapSourceName.trim() || null,
      });
      showImapModal = false;
      imapPassword = "";
      imapSourceName = "";
      selectedSourceId = created.id;
      selectedFolderId = null;
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      imapConnecting = false;
    }
  }

  async function handleConnectSftp() {
    errorMsg = null;
    if (!sftpHost.trim() || !sftpUsername.trim() || !sftpPassword) {
      errorMsg = "Please enter SFTP host, username, and password.";
      return;
    }
    sftpConnecting = true;
    try {
      const created = await invoke<SourceInfo>("connect_sftp_source", {
        host: sftpHost.trim(),
        port: Number(sftpPort) || 22,
        username: sftpUsername.trim(),
        password: sftpPassword,
        remotePath: sftpRemotePath.trim() || "/",
        sourceName: sftpSourceName.trim() || null,
      });
      showSftpModal = false;
      sftpPassword = "";
      sftpSourceName = "";
      selectedSourceId = created.id;
      selectedFolderId = null;
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      sftpConnecting = false;
    }
  }

  async function handleConnectCloudProvider() {
    if (!cloudModalProvider) return;
    errorMsg = null;
    cloudConnecting = true;
    try {
      const isGdrive = cloudModalProvider === "gdrive";
      let created: SourceInfo;
      if (cloudAuthTab === "oauth") {
        if (!cloudClientId.trim() || !cloudClientSecret.trim()) {
          errorMsg = "Please enter both Client ID and Client Secret.";
          cloudConnecting = false;
          return;
        }
        created = await invoke<SourceInfo>(
          isGdrive ? "connect_gdrive_oauth" : "connect_onedrive_oauth",
          {
            clientId: cloudClientId.trim(),
            clientSecret: cloudClientSecret.trim(),
            sourceName: cloudSourceName.trim() || null,
          }
        );
      } else {
        if (!cloudAccessToken.trim()) {
          errorMsg = "Please enter an OAuth Access Token.";
          cloudConnecting = false;
          return;
        }
        created = await invoke<SourceInfo>(
          isGdrive ? "connect_gdrive_token" : "connect_onedrive_token",
          {
            accessToken: cloudAccessToken.trim(),
            sourceName: cloudSourceName.trim() || null,
          }
        );
      }
      cloudModalProvider = null;
      cloudClientId = "";
      cloudClientSecret = "";
      cloudAccessToken = "";
      cloudSourceName = "";
      selectedSourceId = created.id;
      selectedFolderId = null;
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    } finally {
      cloudConnecting = false;
    }
  }

  async function toggleCompanionServer() {
    errorMsg = null;
    companionBusy = true;
    try {
      companionStatus = await invoke<CompanionStatus>(
        companionStatus.running ? "stop_companion" : "start_companion"
      );
    } catch (err) {
      errorMsg = String(err);
    } finally {
      companionBusy = false;
    }
  }

  async function handleSyncAll() {
    loading = true;
    errorMsg = null;
    try {
      for (const src of sources) {
        await invoke<SyncResultDto>("sync_source", { sourceId: src.id });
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
      await invoke("remove_source", { sourceId });
      if (selectedSourceId === sourceId) {
        selectedSourceId = null;
        selectedFolderId = null;
      }
      await refreshAll();
    } catch (err) {
      errorMsg = String(err);
    }
  }

  async function handleOpenDoc(doc: DocumentRecord) {
    try {
      if (doc.source_kind === "box" && doc.external_id) {
        await openUrl(`https://app.box.com/file/${doc.external_id}`);
      } else if (doc.source_kind === "google_drive" && doc.external_id) {
        await openUrl(`https://drive.google.com/file/d/${doc.external_id}/view`);
      } else if (doc.source_kind === "onedrive" && doc.external_id) {
        await openUrl(`https://onedrive.live.com/?id=${encodeURIComponent(doc.external_id)}`);
      } else {
        await openPath(doc.path);
      }
    } catch (err) {
      errorMsg = String(err);
    }
  }

  function sourceKindLabel(kind: SourceKind): string {
    switch (kind) {
      case "box":
        return "Box Cloud";
      case "google_drive":
        return "Google Drive";
      case "onedrive":
        return "OneDrive";
      case "imap":
        return "Email (IMAP)";
      case "sftp":
        return "NAS / SFTP";
      default:
        return "Local";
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

  function selectAllSources() {
    selectedSourceId = null;
    selectedFolderId = null;
    fetchResults();
  }

  function selectSource(sourceId: string) {
    selectedSourceId = sourceId;
    selectedFolderId = null;
    fetchResults();
  }

  function selectFolder(sourceId: string, folderId: string) {
    selectedSourceId = sourceId;
    selectedFolderId = folderId;
    fetchResults();
  }

  function toggleExtension(ext: string) {
    selectedExtension = selectedExtension === ext ? null : ext;
    fetchResults();
  }

  function toggleFuzzy() {
    fuzzy = !fuzzy;
    if (isSearchMode) fetchResults();
  }

  function clearSearch() {
    query = "";
    fetchResults();
  }

  function setSourceKind(kind: SourceKind | "all") {
    sourceKindFilter = kind;
    fetchResults();
  }

  function handleKeydown(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
      e.preventDefault();
      searchInputEl?.focus();
      searchInputEl?.select();
      return;
    }

    if (e.key === "Escape") {
      if (showBoxModal) {
        showBoxModal = false;
      } else if (showImapModal) {
        showImapModal = false;
      } else if (showSftpModal) {
        showSftpModal = false;
      } else if (cloudModalProvider) {
        cloudModalProvider = null;
      } else if (showMobileModal) {
        showMobileModal = false;
      } else if (query) {
        clearSearch();
      }
      return;
    }

    if (showBoxModal || showImapModal || showSftpModal || cloudModalProvider || showMobileModal) return;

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

  onMount(async () => {
    window.addEventListener("keydown", handleKeydown);
    await refreshAll();
    try {
      companionStatus = await invoke<CompanionStatus>("get_companion_status");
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

<div class="flex h-screen flex-col bg-slate-50 text-slate-900">
  <!-- Top Search Bar & Filter Chips -->
  <header class="flex flex-wrap items-center gap-2.5 border-b border-slate-200 bg-white px-4 py-2.5">
    <div class="relative flex-1 min-w-[260px] max-w-2xl">
      <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
      <input
        bind:this={searchInputEl}
        type="text"
        bind:value={query}
        oninput={scheduleSearch}
        placeholder="Full-text search across all documents... (Ctrl+K)"
        class="w-full rounded-lg border border-slate-200 bg-slate-50 py-1.5 pl-9 pr-8 text-sm outline-none transition focus:border-blue-500 focus:bg-white focus:ring-2 focus:ring-blue-100"
      />
      {#if query}
        <button
          type="button"
          onclick={clearSearch}
          class="absolute right-2 top-1/2 -translate-y-1/2 rounded p-0.5 text-slate-400 hover:bg-slate-200 hover:text-slate-600"
          title="Clear search"
        >
          <X class="h-3.5 w-3.5" />
        </button>
      {/if}
    </div>

    <div class="flex flex-wrap items-center gap-1.5">
      {#each QUICK_EXTENSIONS as ext}
        <button
          type="button"
          onclick={() => toggleExtension(ext)}
          class="rounded-full px-2.5 py-1 text-xs font-medium uppercase border transition {selectedExtension === ext
            ? 'bg-blue-600 text-white border-blue-600'
            : 'bg-white text-slate-600 border-slate-200 hover:bg-slate-50'}"
        >
          {ext}
        </button>
      {/each}

      <select
        bind:value={dateFilter}
        onchange={() => fetchResults()}
        class="rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs font-medium text-slate-600 outline-none hover:bg-slate-50"
        title="Filter by modified date"
      >
        <option value="any">Any time</option>
        <option value="7d">Past 7 days</option>
        <option value="30d">Past 30 days</option>
        <option value="year">This year</option>
      </select>

      <div class="inline-flex rounded-lg border border-slate-200 bg-slate-50 p-0.5 text-xs font-medium">
        <button
          type="button"
          onclick={() => setSourceKind("all")}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === 'all'
            ? 'bg-white text-slate-900 shadow-xs'
            : 'text-slate-500 hover:text-slate-700'}"
        >
          All
        </button>
        <button
          type="button"
          onclick={() => setSourceKind("local_fs")}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === 'local_fs'
            ? 'bg-white text-slate-900 shadow-xs'
            : 'text-slate-500 hover:text-slate-700'}"
        >
          Local
        </button>
        <button
          type="button"
          onclick={() => setSourceKind("box")}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === 'box'
            ? 'bg-white text-blue-700 shadow-xs'
            : 'text-slate-500 hover:text-slate-700'}"
        >
          Box
        </button>
        <button
          type="button"
          onclick={() => setSourceKind("google_drive")}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === 'google_drive'
            ? 'bg-white text-emerald-700 shadow-xs'
            : 'text-slate-500 hover:text-slate-700'}"
        >
          GDrive
        </button>
        <button
          type="button"
          onclick={() => setSourceKind("onedrive")}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === 'onedrive'
            ? 'bg-white text-sky-700 shadow-xs'
            : 'text-slate-500 hover:text-slate-700'}"
        >
          OneDrive
        </button>
        <button
          type="button"
          onclick={() => setSourceKind("imap")}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === 'imap'
            ? 'bg-white text-purple-700 shadow-xs'
            : 'text-slate-500 hover:text-slate-700'}"
        >
          Email
        </button>
        <button
          type="button"
          onclick={() => setSourceKind("sftp")}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === 'sftp'
            ? 'bg-white text-teal-700 shadow-xs'
            : 'text-slate-500 hover:text-slate-700'}"
        >
          NAS
        </button>
      </div>

      <select
        bind:value={searchMode}
        onchange={() => {
          if (isSearchMode) fetchResults();
        }}
        class="rounded-lg border border-indigo-200 bg-indigo-50/70 px-2 py-1 text-xs font-medium text-indigo-700 outline-none hover:bg-indigo-50"
        title="Search ranking mode"
      >
        <option value="hybrid">Hybrid (BM25 + Vector)</option>
        <option value="keyword">Keyword + Fuzzy</option>
        <option value="semantic">Semantic Vectors</option>
      </select>

      <button
        type="button"
        onclick={toggleFuzzy}
        class="inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-xs font-medium border transition {fuzzy
          ? 'bg-indigo-50 text-indigo-700 border-indigo-200'
          : 'bg-white text-slate-500 border-slate-200 hover:bg-slate-50'}"
        title="Toggle typo-tolerant fuzzy search"
      >
        <Sparkles class="h-3 w-3" />
        Fuzzy
      </button>

      <button
        type="button"
        onclick={handleSyncAll}
        disabled={loading}
        class="ml-1 inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50 disabled:opacity-50"
        title="Re-scan all sources"
      >
        <RefreshCw class="h-3.5 w-3.5 {loading ? 'animate-spin' : ''}" />
        Sync
      </button>

      <button
        type="button"
        onclick={() => (showMobileModal = true)}
        class="inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition {companionStatus.running
          ? 'border-emerald-300 bg-emerald-50 text-emerald-700 hover:bg-emerald-100'
          : 'border-slate-200 bg-white text-slate-600 hover:bg-slate-50'}"
        title="Pair iOS / Mobile Companion App"
      >
        <Smartphone class="h-3.5 w-3.5" />
        Mobile
      </button>
    </div>
  </header>

  {#if errorMsg}
    <div class="flex items-center justify-between border-b border-amber-200 bg-amber-50 px-4 py-1.5 text-xs text-amber-800">
      <span>{errorMsg}</span>
      <button type="button" onclick={() => (errorMsg = null)} class="font-medium underline">Dismiss</button>
    </div>
  {/if}

  <!-- 3-Pane Main Workspace -->
  <main class="grid flex-1 min-h-0 grid-cols-[260px_1fr_360px]">
    <!-- Left Sidebar: Sources & Folders -->
    <aside class="flex flex-col border-r border-slate-200 bg-slate-50/70 p-3 overflow-y-auto">
      <div class="mb-2 flex items-center justify-between gap-1 px-1">
        <span class="text-xs font-semibold uppercase tracking-wider text-slate-500">Sources</span>
      </div>
      <div class="mb-2 grid grid-cols-2 gap-1">
        <button
          type="button"
          onclick={handleAddLocalFolder}
          disabled={loading}
          class="inline-flex items-center justify-center gap-1 rounded-md bg-blue-600 px-1.5 py-1 text-[11px] font-medium text-white hover:bg-blue-700 disabled:opacity-50"
          title="Add local folder"
        >
          <FolderPlus class="h-3.5 w-3.5" />
          Folder
        </button>
        <button
          type="button"
          onclick={() => (showBoxModal = true)}
          disabled={loading}
          class="inline-flex items-center justify-center gap-1 rounded-md border border-blue-200 bg-blue-50 px-1.5 py-1 text-[11px] font-medium text-blue-700 hover:bg-blue-100 disabled:opacity-50"
          title="Connect Box Cloud"
        >
          <Cloud class="h-3.5 w-3.5" />
          Box
        </button>
        <button
          type="button"
          onclick={() => (showImapModal = true)}
          disabled={loading}
          class="inline-flex items-center justify-center gap-1 rounded-md border border-purple-200 bg-purple-50 px-1.5 py-1 text-[11px] font-medium text-purple-700 hover:bg-purple-100 disabled:opacity-50"
          title="Connect Email (IMAP)"
        >
          <Mail class="h-3.5 w-3.5" />
          Email
        </button>
        <button
          type="button"
          onclick={() => (showSftpModal = true)}
          disabled={loading}
          class="inline-flex items-center justify-center gap-1 rounded-md border border-teal-200 bg-teal-50 px-1.5 py-1 text-[11px] font-medium text-teal-700 hover:bg-teal-100 disabled:opacity-50"
          title="Connect NAS / SFTP"
        >
          <Server class="h-3.5 w-3.5" />
          NAS/SFTP
        </button>
        <button
          type="button"
          onclick={() => {
            cloudAuthTab = "oauth";
            cloudModalProvider = "gdrive";
          }}
          disabled={loading}
          class="inline-flex items-center justify-center gap-1 rounded-md border border-emerald-200 bg-emerald-50 px-1.5 py-1 text-[11px] font-medium text-emerald-700 hover:bg-emerald-100 disabled:opacity-50"
          title="Connect Google Drive"
        >
          <Cloud class="h-3.5 w-3.5" />
          GDrive
        </button>
        <button
          type="button"
          onclick={() => {
            cloudAuthTab = "oauth";
            cloudModalProvider = "onedrive";
          }}
          disabled={loading}
          class="inline-flex items-center justify-center gap-1 rounded-md border border-sky-200 bg-sky-50 px-1.5 py-1 text-[11px] font-medium text-sky-700 hover:bg-sky-100 disabled:opacity-50"
          title="Connect OneDrive"
        >
          <Cloud class="h-3.5 w-3.5" />
          OneDrive
        </button>
      </div>

      <button
        type="button"
        onclick={selectAllSources}
        class="mb-2 flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm transition {selectedSourceId === null
          ? 'bg-blue-50 font-medium text-blue-700'
          : 'text-slate-700 hover:bg-slate-200/60'}"
      >
        <Layers class="h-4 w-4 shrink-0" />
        <span class="truncate">All Sources</span>
      </button>

      {#if sources.length === 0}
        <div class="rounded-lg border border-dashed border-slate-300 bg-white p-3 text-xs text-slate-500">
          Click <strong>Add Folder</strong> to connect a local project directory and start live indexing.
        </div>
      {:else}
        <ul class="space-y-2">
          {#each sources as source}
            <li>
              <div
                class="group flex items-center justify-between rounded-md px-2 py-1.5 text-sm transition {selectedSourceId === source.id && selectedFolderId === null
                  ? 'bg-blue-50 font-medium text-blue-700'
                  : 'text-slate-700 hover:bg-slate-200/60'}"
              >
                <button
                  type="button"
                  onclick={() => selectSource(source.id)}
                  class="flex min-w-0 flex-1 items-center gap-2 text-left"
                >
                  {#if source.kind === "local_fs"}
                    <Folder class="h-4 w-4 text-amber-500 shrink-0" />
                  {:else if source.kind === "imap"}
                    <Mail class="h-4 w-4 text-purple-500 shrink-0" />
                  {:else if source.kind === "sftp"}
                    <Server class="h-4 w-4 text-teal-600 shrink-0" />
                  {:else}
                    <Cloud class="h-4 w-4 text-blue-500 shrink-0" />
                  {/if}
                  <span class="truncate" title={source.root_path}>{source.name}</span>
                </button>
                <div class="flex items-center gap-1 opacity-0 transition group-hover:opacity-100">
                  <button
                    type="button"
                    onclick={() => handleSyncSource(source.id)}
                    class="rounded p-1 text-slate-400 hover:bg-slate-200 hover:text-slate-700"
                    title="Re-scan folder"
                  >
                    <RefreshCw class="h-3 w-3" />
                  </button>
                  <button
                    type="button"
                    onclick={() => handleRemoveSource(source.id)}
                    class="rounded p-1 text-slate-400 hover:bg-red-100 hover:text-red-600"
                    title="Remove source"
                  >
                    <Trash2 class="h-3 w-3" />
                  </button>
                </div>
              </div>

              <FolderTree
                sourceId={source.id}
                parentId={null}
                allFolders={folders}
                {selectedFolderId}
                onSelect={selectFolder}
              />
            </li>
          {/each}
        </ul>
      {/if}
    </aside>

    <!-- Center Pane: Search Results OR File Explorer -->
    <section class="flex flex-col border-r border-slate-200 bg-white overflow-y-auto">
      <div class="flex items-center justify-between border-b border-slate-100 px-4 py-2 text-xs text-slate-500">
        <span class="font-medium text-slate-700">
          {isSearchMode ? `Search Results for "${query.trim()}"` : "Documents"}
        </span>
        <span>
          {isSearchMode ? `${searchHits.length} matches` : `${documents.length} shown`}
        </span>
      </div>

      {#if isSearchMode}
        {#if searchHits.length === 0}
          <div class="flex flex-1 flex-col items-center justify-center p-8 text-center text-slate-400">
            <Search class="mb-2 h-10 w-10 text-slate-300" />
            <p class="text-sm font-medium text-slate-600">No Full-Text Matches</p>
            <p class="mt-1 max-w-sm text-xs text-slate-500">
              Try different keywords, enable Fuzzy search, or clear active file type/date filters.
            </p>
          </div>
        {:else}
          <ul class="divide-y divide-slate-100">
            {#each searchHits as hit}
              <li>
                <button
                  type="button"
                  onclick={() => (selectedDoc = hit.document)}
                  class="flex w-full items-start justify-between gap-3 px-4 py-3 text-left transition hover:bg-slate-50 {selectedDoc?.id === hit.document.id ? 'bg-blue-50/70' : ''}"
                >
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-2">
                      <span class="truncate text-sm font-medium text-slate-900">{hit.document.name}</span>
                      {#if hit.document.extension}
                        <span class="shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-slate-600">
                          {hit.document.extension}
                        </span>
                      {/if}
                    </div>
                    <p class="mt-0.5 truncate text-xs text-slate-500">
                      {sourceKindLabel(hit.document.source_kind)} &middot; {formatBytes(hit.document.size_bytes)} &middot; {formatDate(hit.document.modified_at)}
                    </p>
                    {#if hit.snippet}
                      <p class="mt-1.5 line-clamp-2 text-xs leading-relaxed text-slate-600 [&>b]:rounded [&>b]:bg-amber-100 [&>b]:px-0.5 [&>b]:font-semibold [&>b]:text-slate-900">
                        {@html hit.snippet}
                      </p>
                    {/if}
                  </div>
                  <span class="shrink-0 rounded-full bg-blue-50 px-2 py-0.5 text-xs font-semibold text-blue-700">
                    {Math.round(hit.score * 100)}%
                  </span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {:else if documents.length === 0}
        <div class="flex flex-1 flex-col items-center justify-center p-8 text-center text-slate-400">
          <FileText class="mb-2 h-10 w-10 text-slate-300" />
          <p class="text-sm font-medium text-slate-600">
            {sources.length === 0 ? "No Folders Connected" : "No Matching Documents"}
          </p>
          <p class="mt-1 max-w-sm text-xs text-slate-500">
            {sources.length === 0
              ? "Add a local folder from the sidebar to scan its files and watch for live changes."
              : "Try clearing the extension filter."}
          </p>
        </div>
      {:else}
        <ul class="divide-y divide-slate-100">
          {#each documents as doc}
            <li>
              <button
                type="button"
                onclick={() => (selectedDoc = doc)}
                class="flex w-full items-start justify-between gap-3 px-4 py-2.5 text-left transition hover:bg-slate-50 {selectedDoc?.id === doc.id ? 'bg-blue-50/70' : ''}"
              >
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="truncate text-sm font-medium text-slate-900">{doc.name}</span>
                    {#if doc.extension}
                      <span class="shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-slate-600">
                        {doc.extension}
                      </span>
                    {/if}
                  </div>
                  <p class="mt-0.5 truncate text-xs text-slate-500">
                    {sourceKindLabel(doc.source_kind)} &middot; {formatBytes(doc.size_bytes)} &middot; {formatDate(doc.modified_at)}
                  </p>
                </div>
                <span class="shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium {doc.index_status === 'indexed'
                  ? 'bg-emerald-50 text-emerald-700'
                  : doc.index_status === 'failed'
                    ? 'bg-red-50 text-red-700'
                    : 'bg-slate-100 text-slate-500'}">
                  {doc.index_status}
                </span>
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <!-- Right Pane: Preview -->
    <aside class="flex flex-col bg-slate-50/40 p-4 overflow-y-auto">
      <div class="mb-3 text-xs font-semibold uppercase tracking-wider text-slate-500">Preview</div>

      {#if selectedDoc}
        <div class="flex flex-1 min-h-0 flex-col gap-3">
          <div class="rounded-lg border border-slate-200 bg-white p-3.5">
            <h2 class="text-sm font-semibold text-slate-900 break-words">{selectedDoc.name}</h2>
            <p class="mt-1 text-xs text-slate-500 break-all">{selectedDoc.path}</p>

            <dl class="mt-3 grid grid-cols-[90px_1fr] gap-y-1.5 text-xs border-t border-slate-100 pt-3">
              <dt class="text-slate-400">Source</dt>
              <dd class="text-slate-700 font-medium uppercase">{selectedDoc.source_kind}</dd>

              <dt class="text-slate-400">Type</dt>
              <dd class="text-slate-700">{selectedDoc.mime_type ?? selectedDoc.extension ?? "Unknown"}</dd>

              <dt class="text-slate-400">Size</dt>
              <dd class="text-slate-700">{formatBytes(selectedDoc.size_bytes)}</dd>

              <dt class="text-slate-400">Modified</dt>
              <dd class="text-slate-700">{formatDate(selectedDoc.modified_at)}</dd>

              <dt class="text-slate-400">Index</dt>
              <dd class="text-slate-700 capitalize">{selectedDoc.index_status}</dd>
            </dl>
          </div>

          <div class="flex flex-wrap items-center gap-2 text-xs">
            {#if selectedDoc.source_kind === "local_fs" || selectedDoc.source_kind === "box" || selectedDoc.source_kind === "google_drive" || selectedDoc.source_kind === "onedrive"}
              <button
                type="button"
                onclick={() => selectedDoc && handleOpenDoc(selectedDoc)}
                class="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-slate-700 hover:bg-slate-50"
              >
                <ExternalLink class="h-3.5 w-3.5" />
                {selectedDoc.source_kind === "local_fs"
                  ? "Open"
                  : `Open in ${sourceKindLabel(selectedDoc.source_kind)}`}
              </button>
            {/if}
            <button
              type="button"
              onclick={() => selectedDoc && handleCopyPath(selectedDoc)}
              class="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-slate-700 hover:bg-slate-50"
            >
              {#if copied}
                <Check class="h-3.5 w-3.5 text-emerald-600" /> Copied
              {:else}
                <Copy class="h-3.5 w-3.5" /> Copy Path
              {/if}
            </button>
            {#if selectedDoc.source_kind === "local_fs"}
              <button
                type="button"
                onclick={() => selectedDoc && handleRevealDoc(selectedDoc)}
                class="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-slate-700 hover:bg-slate-50"
              >
                <FolderOpen class="h-3.5 w-3.5" /> Show in Explorer
              </button>
            {/if}
          </div>

          <div class="flex flex-1 min-h-0 flex-col rounded-lg border border-slate-200 bg-white p-3.5">
            <div class="mb-2 flex items-center justify-between">
              <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400">
                Extracted Text
              </span>
              {#if selectedDoc.text_preview}
                <span class="text-[10px] text-slate-400">
                  {selectedDoc.text_preview.length.toLocaleString()} chars
                </span>
              {/if}
            </div>

            {#if selectedDoc.text_preview}
              <pre class="flex-1 overflow-y-auto whitespace-pre-wrap break-words font-sans text-xs leading-relaxed text-slate-700">{selectedDoc.text_preview}</pre>
            {:else if selectedDoc.index_status === "pending"}
              <p class="text-xs text-slate-400">Extracting & indexing text in the background...</p>
            {:else if selectedDoc.index_status === "skipped"}
              <p class="text-xs text-slate-400">Binary or media file — indexed by filename only.</p>
            {:else if selectedDoc.index_status === "failed"}
              <p class="text-xs text-red-600">
                Extraction failed: {selectedDoc.error_message ?? "Unknown error"}
              </p>
            {:else}
              <p class="text-xs text-slate-400">No text content extracted from this file.</p>
            {/if}
          </div>
        </div>
      {:else}
        <div class="flex flex-1 items-center justify-center text-center text-xs text-slate-400">
          Select a document to preview its metadata and extracted content.
        </div>
      {/if}
    </aside>
  </main>

  <!-- Bottom Status Bar -->
  <footer class="flex items-center justify-between border-t border-slate-200 bg-white px-4 py-1.5 text-xs text-slate-500">
    <div>
      {#if status}
        Sources: <strong class="text-slate-700">{status.sources_count}</strong>
        &middot; Documents: <strong class="text-slate-700">{status.documents_count}</strong>
        &middot; Full-text indexed: <strong class="text-slate-700">{status.indexed_count}</strong>
      {:else}
        Connecting to Rust backend...
      {/if}
    </div>
    <div class="text-slate-400">v0.3.0 &middot; OS Keyring &middot; iOS Companion Ready &middot; Hybrid Search</div>
  </footer>

  <!-- iOS / Mobile Companion Modal -->
  {#if showMobileModal}
    <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
      <div class="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-xl">
        <div class="mb-3 flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Smartphone class="h-5 w-5 text-blue-600" />
            <h2 class="text-base font-semibold text-slate-900">iOS / Mobile Companion</h2>
          </div>
          <button
            type="button"
            onclick={() => (showMobileModal = false)}
            class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <p class="mb-4 text-xs text-slate-600 leading-relaxed">
          Start the local Wi-Fi companion server to search your entire desktop &amp; cloud index from your iPhone or iPad. Protected by a random per-session token.
        </p>

        {#if companionStatus.running && companionStatus.url}
          <div class="flex flex-col items-center gap-3 rounded-lg border border-slate-200 bg-slate-50 p-4">
            {#if companionStatus.qr_svg}
              <div class="rounded-lg bg-white p-2 shadow-xs">
                {@html companionStatus.qr_svg}
              </div>
            {/if}
            <code class="w-full break-all rounded bg-white px-2.5 py-1.5 text-center font-mono text-[11px] text-slate-700 border border-slate-200">
              {companionStatus.url}
            </code>
            <p class="text-center text-[11px] text-slate-500">
              1. Scan QR with iPhone Camera (same Wi-Fi).<br />
              2. In Safari, tap <strong>Share &rarr; Add to Home Screen</strong> for a full-screen iOS app.
            </p>
          </div>
        {:else}
          <div class="rounded-lg border border-dashed border-slate-300 bg-slate-50 p-4 text-center text-xs text-slate-500">
            Companion server is currently <strong>stopped</strong>.
          </div>
        {/if}

        <div class="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onclick={() => (showMobileModal = false)}
            class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
          >
            Close
          </button>
          <button
            type="button"
            onclick={toggleCompanionServer}
            disabled={companionBusy}
            class="inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-medium text-white disabled:opacity-50 {companionStatus.running
              ? 'bg-red-600 hover:bg-red-700'
              : 'bg-blue-600 hover:bg-blue-700'}"
          >
            {companionStatus.running ? "Stop Companion Server" : "Start Companion Server"}
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Connect Google Drive / OneDrive Modal -->
  {#if cloudModalProvider}
    {@const isGdrive = cloudModalProvider === "gdrive"}
    <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
      <div class="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-xl">
        <div class="mb-3 flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Cloud class="h-5 w-5 {isGdrive ? 'text-emerald-600' : 'text-sky-600'}" />
            <h2 class="text-base font-semibold text-slate-900">
              Connect {isGdrive ? "Google Drive" : "OneDrive"}
            </h2>
          </div>
          <button
            type="button"
            onclick={() => (cloudModalProvider = null)}
            class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <div class="mb-4 flex rounded-lg bg-slate-100 p-1 text-xs font-medium">
          <button
            type="button"
            onclick={() => (cloudAuthTab = "oauth")}
            class="flex-1 rounded-md py-1.5 transition {cloudAuthTab === 'oauth'
              ? 'bg-white text-slate-900 shadow-xs'
              : 'text-slate-500 hover:text-slate-700'}"
          >
            OAuth 2.0 (Browser)
          </button>
          <button
            type="button"
            onclick={() => (cloudAuthTab = "token")}
            class="flex-1 rounded-md py-1.5 transition {cloudAuthTab === 'token'
              ? 'bg-white text-slate-900 shadow-xs'
              : 'text-slate-500 hover:text-slate-700'}"
          >
            Access Token
          </button>
        </div>

        <div class="space-y-3 text-xs">
          <div>
            <label for="cloud-name" class="mb-1 block font-medium text-slate-700">Display Name (optional)</label>
            <input
              id="cloud-name"
              type="text"
              bind:value={cloudSourceName}
              placeholder={isGdrive ? "e.g. Project Google Drive" : "e.g. Work OneDrive"}
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
            />
          </div>

          {#if cloudAuthTab === "oauth"}
            <div>
              <label for="cloud-cid" class="mb-1 block font-medium text-slate-700">Client ID</label>
              <input
                id="cloud-cid"
                type="text"
                bind:value={cloudClientId}
                placeholder={isGdrive ? "Google Cloud OAuth Client ID" : "Azure App Client ID"}
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
              />
            </div>
            <div>
              <label for="cloud-secret" class="mb-1 block font-medium text-slate-700">Client Secret</label>
              <input
                id="cloud-secret"
                type="password"
                bind:value={cloudClientSecret}
                placeholder="OAuth Client Secret"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
              />
            </div>
            <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500">
              Redirect URI: <code class="font-mono text-slate-700">{isGdrive ? "http://127.0.0.1:42814/callback" : "http://127.0.0.1:42815/callback"}</code>. Tokens are stored securely in your OS Keyring.
            </p>
          {:else}
            <div>
              <label for="cloud-tok" class="mb-1 block font-medium text-slate-700">OAuth Access Token</label>
              <input
                id="cloud-tok"
                type="password"
                bind:value={cloudAccessToken}
                placeholder="Paste OAuth2 Bearer Access Token"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
              />
            </div>
          {/if}
        </div>

        <div class="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onclick={() => (cloudModalProvider = null)}
            disabled={cloudConnecting}
            class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
          >
            Cancel
          </button>
          <button
            type="button"
            onclick={handleConnectCloudProvider}
            disabled={cloudConnecting}
            class="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
          >
            {#if cloudConnecting}
              <RefreshCw class="h-3.5 w-3.5 animate-spin" />
              {cloudAuthTab === "oauth" ? "Waiting for Browser..." : "Connecting..."}
            {:else}
              {cloudAuthTab === "oauth" ? `Sign in with ${isGdrive ? "Google" : "Microsoft"}` : "Connect"}
            {/if}
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Connect NAS / SFTP Modal -->
  {#if showSftpModal}
    <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
      <div class="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-xl">
        <div class="mb-3 flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Server class="h-5 w-5 text-teal-600" />
            <h2 class="text-base font-semibold text-slate-900">Connect NAS / SFTP</h2>
          </div>
          <button
            type="button"
            onclick={() => (showSftpModal = false)}
            class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <div class="space-y-3 text-xs">
          <div>
            <label for="sftp-name" class="mb-1 block font-medium text-slate-700">Display Name (optional)</label>
            <input
              id="sftp-name"
              type="text"
              bind:value={sftpSourceName}
              placeholder="e.g. Office NAS"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-teal-500"
            />
          </div>
          <div class="grid grid-cols-[1fr_90px] gap-2">
            <div>
              <label for="sftp-host" class="mb-1 block font-medium text-slate-700">Host / IP</label>
              <input
                id="sftp-host"
                type="text"
                bind:value={sftpHost}
                placeholder="192.168.1.50 or nas.local"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-teal-500"
              />
            </div>
            <div>
              <label for="sftp-port" class="mb-1 block font-medium text-slate-700">Port</label>
              <input
                id="sftp-port"
                type="number"
                bind:value={sftpPort}
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-teal-500"
              />
            </div>
          </div>
          <div>
            <label for="sftp-user" class="mb-1 block font-medium text-slate-700">Username</label>
            <input
              id="sftp-user"
              type="text"
              bind:value={sftpUsername}
              placeholder="sftp-user"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-teal-500"
            />
          </div>
          <div>
            <label for="sftp-pass" class="mb-1 block font-medium text-slate-700">Password</label>
            <input
              id="sftp-pass"
              type="password"
              bind:value={sftpPassword}
              placeholder="SSH / SFTP password"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-teal-500"
            />
          </div>
          <div>
            <label for="sftp-path" class="mb-1 block font-medium text-slate-700">Remote Directory</label>
            <input
              id="sftp-path"
              type="text"
              bind:value={sftpRemotePath}
              placeholder="/projects"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-teal-500"
            />
          </div>
          <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500">
            Recursively scans the remote SFTP directory (skipping Synology <code>@eaDir</code> and <code>#recycle</code>) and extracts document text on demand.
          </p>
        </div>

        <div class="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onclick={() => (showSftpModal = false)}
            disabled={sftpConnecting}
            class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
          >
            Cancel
          </button>
          <button
            type="button"
            onclick={handleConnectSftp}
            disabled={sftpConnecting}
            class="inline-flex items-center gap-1.5 rounded-lg bg-teal-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-teal-700 disabled:opacity-50"
          >
            {#if sftpConnecting}
              <RefreshCw class="h-3.5 w-3.5 animate-spin" />
              Connecting...
            {:else}
              Connect NAS / SFTP
            {/if}
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Connect Email (IMAP) Modal -->
  {#if showImapModal}
    <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
      <div class="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-xl">
        <div class="mb-3 flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Mail class="h-5 w-5 text-purple-600" />
            <h2 class="text-base font-semibold text-slate-900">Connect Email (IMAP)</h2>
          </div>
          <button
            type="button"
            onclick={() => (showImapModal = false)}
            class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <div class="space-y-3 text-xs">
          <div>
            <label for="imap-name" class="mb-1 block font-medium text-slate-700">Display Name (optional)</label>
            <input
              id="imap-name"
              type="text"
              bind:value={imapSourceName}
              placeholder="e.g. Project Inbox"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-purple-500"
            />
          </div>
          <div class="grid grid-cols-[1fr_90px] gap-2">
            <div>
              <label for="imap-host" class="mb-1 block font-medium text-slate-700">IMAP Host</label>
              <input
                id="imap-host"
                type="text"
                bind:value={imapHost}
                placeholder="imap.gmail.com"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-purple-500"
              />
            </div>
            <div>
              <label for="imap-port" class="mb-1 block font-medium text-slate-700">Port</label>
              <input
                id="imap-port"
                type="number"
                bind:value={imapPort}
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-purple-500"
              />
            </div>
          </div>
          <div>
            <label for="imap-user" class="mb-1 block font-medium text-slate-700">Email / Username</label>
            <input
              id="imap-user"
              type="email"
              bind:value={imapUsername}
              placeholder="you@example.com"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-purple-500"
            />
          </div>
          <div>
            <label for="imap-pass" class="mb-1 block font-medium text-slate-700">Password / App Password</label>
            <input
              id="imap-pass"
              type="password"
              bind:value={imapPassword}
              placeholder="App-specific IMAP password"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-purple-500"
            />
          </div>
          <div class="grid grid-cols-2 gap-2">
            <div>
              <label for="imap-mbox" class="mb-1 block font-medium text-slate-700">Mailbox</label>
              <input
                id="imap-mbox"
                type="text"
                bind:value={imapMailbox}
                placeholder="INBOX"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-purple-500"
              />
            </div>
            <div>
              <label for="imap-max" class="mb-1 block font-medium text-slate-700">Max Recent Emails</label>
              <input
                id="imap-max"
                type="number"
                min="1"
                max="500"
                bind:value={imapMaxMessages}
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-purple-500"
              />
            </div>
          </div>
          <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500">
            Indexes both email bodies and PDF/Word/Excel attachments via TLS. For Gmail or Outlook, use an App Password.
          </p>
        </div>

        <div class="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onclick={() => (showImapModal = false)}
            disabled={imapConnecting}
            class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
          >
            Cancel
          </button>
          <button
            type="button"
            onclick={handleConnectImap}
            disabled={imapConnecting}
            class="inline-flex items-center gap-1.5 rounded-lg bg-purple-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-purple-700 disabled:opacity-50"
          >
            {#if imapConnecting}
              <RefreshCw class="h-3.5 w-3.5 animate-spin" />
              Connecting...
            {:else}
              Connect Mailbox
            {/if}
          </button>
        </div>
      </div>
    </div>
  {/if}

  <!-- Connect Box Modal -->
  {#if showBoxModal}
    <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
      <div class="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-xl">
        <div class="mb-3 flex items-center justify-between">
          <div class="flex items-center gap-2">
            <Cloud class="h-5 w-5 text-blue-600" />
            <h2 class="text-base font-semibold text-slate-900">Connect Box Cloud</h2>
          </div>
          <button
            type="button"
            onclick={() => (showBoxModal = false)}
            class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <div class="mb-4 flex rounded-lg bg-slate-100 p-1 text-xs font-medium">
          <button
            type="button"
            onclick={() => (boxAuthTab = "oauth")}
            class="flex-1 rounded-md py-1.5 transition {boxAuthTab === 'oauth'
              ? 'bg-white text-slate-900 shadow-xs'
              : 'text-slate-500 hover:text-slate-700'}"
          >
            OAuth 2.0 (Browser)
          </button>
          <button
            type="button"
            onclick={() => (boxAuthTab = "token")}
            class="flex-1 rounded-md py-1.5 transition {boxAuthTab === 'token'
              ? 'bg-white text-slate-900 shadow-xs'
              : 'text-slate-500 hover:text-slate-700'}"
          >
            Developer Token
          </button>
        </div>

        <div class="space-y-3 text-xs">
          <div>
            <label for="box-name" class="mb-1 block font-medium text-slate-700">Display Name (optional)</label>
            <input
              id="box-name"
              type="text"
              bind:value={boxSourceName}
              placeholder="e.g. Box Cloud"
              class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
            />
          </div>

          {#if boxAuthTab === "oauth"}
            <div>
              <label for="box-cid" class="mb-1 block font-medium text-slate-700">Client ID</label>
              <input
                id="box-cid"
                type="text"
                bind:value={boxClientId}
                placeholder="Box App Client ID"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
              />
            </div>
            <div>
              <label for="box-secret" class="mb-1 block font-medium text-slate-700">Client Secret</label>
              <input
                id="box-secret"
                type="password"
                bind:value={boxClientSecret}
                placeholder="Box App Client Secret"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
              />
            </div>
            <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500">
              Add <code class="font-mono text-slate-700">http://127.0.0.1:42813/callback</code> as a Redirect URI in your Box Developer Console app.
            </p>
          {:else}
            <div>
              <label for="box-tok" class="mb-1 block font-medium text-slate-700">Developer Token</label>
              <input
                id="box-tok"
                type="password"
                bind:value={boxDevToken}
                placeholder="Paste 60-minute Box Developer Token"
                class="w-full rounded-lg border border-slate-200 px-3 py-1.5 text-sm outline-none focus:border-blue-500"
              />
            </div>
            <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500">
              Generate a quick test token in Box Developer Console &rarr; Configuration &rarr; Developer Token.
            </p>
          {/if}
        </div>

        <div class="mt-5 flex justify-end gap-2">
          <button
            type="button"
            onclick={() => (showBoxModal = false)}
            disabled={boxConnecting}
            class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
          >
            Cancel
          </button>
          <button
            type="button"
            onclick={handleConnectBox}
            disabled={boxConnecting}
            class="inline-flex items-center gap-1.5 rounded-lg bg-blue-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-blue-700 disabled:opacity-50"
          >
            {#if boxConnecting}
              <RefreshCw class="h-3.5 w-3.5 animate-spin" />
              {boxAuthTab === "oauth" ? "Waiting for Browser..." : "Connecting..."}
            {:else}
              {boxAuthTab === "oauth" ? "Sign in with Box" : "Connect"}
            {/if}
          </button>
        </div>
      </div>
    </div>
  {/if}
</div>
