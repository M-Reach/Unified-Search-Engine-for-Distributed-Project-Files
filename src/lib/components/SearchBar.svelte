<script lang="ts">
  import { Search, Sparkles, RefreshCw, Smartphone, Sun, Moon, X } from "lucide-svelte";
  import { QUICK_EXTENSIONS, type DateFilter } from "../format";
  import type { CompanionStatus, SearchMode, SourceKind } from "../types";
  import BrandLogo from "./BrandLogo.svelte";

  interface Props {
    query: string;
    selectedExtension: string | null;
    dateFilter: DateFilter;
    sourceKindFilter: SourceKind | "all";
    searchMode: SearchMode;
    fuzzy: boolean;
    loading: boolean;
    darkMode: boolean;
    companionStatus: CompanionStatus;
    inputEl?: HTMLInputElement | null;
    onQueryInput: () => void;
    onClearSearch: () => void;
    onToggleExtension: (ext: string) => void;
    onDateFilterChange: () => void;
    onSelectSourceKind: (kind: SourceKind | "all") => void;
    onSearchModeChange: () => void;
    onToggleFuzzy: () => void;
    onSyncAll: () => void;
    onOpenMobileModal: () => void;
    onToggleTheme: () => void;
  }

  let {
    query = $bindable(),
    selectedExtension,
    dateFilter = $bindable(),
    sourceKindFilter,
    searchMode = $bindable(),
    fuzzy,
    loading,
    darkMode,
    companionStatus,
    inputEl = $bindable(null),
    onQueryInput,
    onClearSearch,
    onToggleExtension,
    onDateFilterChange,
    onSelectSourceKind,
    onSearchModeChange,
    onToggleFuzzy,
    onSyncAll,
    onOpenMobileModal,
    onToggleTheme,
  }: Props = $props();

  const SOURCE_KIND_TABS: Array<{
    value: SourceKind | "all";
    label: string;
  }> = [
    { value: "all", label: "All" },
    { value: "local_fs", label: "Local" },
    { value: "box", label: "Box" },
    { value: "google_drive", label: "GDrive" },
    { value: "onedrive", label: "OneDrive" },
    { value: "imap", label: "Email" },
    { value: "sftp", label: "NAS" },
  ];
</script>

<header class="border-b border-slate-200 bg-white dark:border-slate-800 dark:bg-slate-900">
  <!-- Row 1: Brand Identity, Primary Search Bar, and App Actions -->
  <div class="flex items-center gap-3 px-4 py-2.5">
    <div class="flex w-[244px] shrink-0 items-center gap-2.5">
      <BrandLogo size="md" />
      <div class="min-w-0 leading-tight">
        <div class="truncate text-sm font-semibold tracking-tight text-slate-900 dark:text-slate-100">
          Unified Search
        </div>
        <div class="truncate text-[10px] font-medium text-slate-400 dark:text-slate-500">
          Distributed Project Index
        </div>
      </div>
    </div>

    <div class="relative flex-1 max-w-2xl">
      <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400 dark:text-slate-500" />
      <input
        bind:this={inputEl}
        type="text"
        bind:value={query}
        oninput={onQueryInput}
        placeholder="Search across all connected files, PDFs, emails, and cloud drives..."
        class="w-full rounded-lg border border-slate-200 bg-slate-50/90 py-1.5 pl-9 pr-16 text-sm text-slate-900 placeholder:text-slate-400 outline-none transition focus:border-indigo-500 focus:bg-white focus:ring-2 focus:ring-indigo-500/15 dark:border-slate-700/80 dark:bg-slate-800/70 dark:text-slate-100 dark:placeholder:text-slate-500 dark:focus:border-indigo-400 dark:focus:bg-slate-800 dark:focus:ring-indigo-400/20"
      />
      {#if query}
        <button
          type="button"
          onclick={onClearSearch}
          class="absolute right-2 top-1/2 -translate-y-1/2 rounded p-0.5 text-slate-400 hover:bg-slate-200 hover:text-slate-600 dark:hover:bg-slate-700 dark:hover:text-slate-200"
          title="Clear search (Esc)"
        >
          <X class="h-3.5 w-3.5" />
        </button>
      {:else}
        <kbd class="pointer-events-none absolute right-2.5 top-1/2 -translate-y-1/2 rounded border border-slate-200 bg-white px-1.5 py-0.5 font-mono text-[10px] font-medium text-slate-400 shadow-2xs dark:border-slate-700 dark:bg-slate-900 dark:text-slate-500">
          Ctrl K
        </kbd>
      {/if}
    </div>

    <div class="ml-auto flex items-center gap-1.5">
      <button
        type="button"
        onclick={onSyncAll}
        disabled={loading}
        class="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-700 transition hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700/80"
        title="Re-scan all sources"
      >
        <RefreshCw class="h-3.5 w-3.5 {loading ? 'animate-spin text-indigo-600 dark:text-indigo-400' : 'text-slate-500 dark:text-slate-400'}" />
        Sync
      </button>

      <button
        type="button"
        onclick={onOpenMobileModal}
        class="inline-flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-xs font-medium transition {companionStatus.running
          ? 'border-emerald-300 bg-emerald-50 text-emerald-700 hover:bg-emerald-100 dark:border-emerald-700/70 dark:bg-emerald-950/60 dark:text-emerald-300 dark:hover:bg-emerald-900/50'
          : 'border-slate-200 bg-white text-slate-700 hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700/80'}"
        title="Pair iOS / Mobile Companion App"
      >
        <Smartphone class="h-3.5 w-3.5" />
        Mobile
      </button>

      <button
        type="button"
        onclick={onToggleTheme}
        class="inline-flex items-center justify-center rounded-lg border border-slate-200 bg-white p-1.5 text-slate-600 transition hover:bg-slate-50 hover:text-slate-900 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300 dark:hover:bg-slate-700/80 dark:hover:text-white"
        title={darkMode ? "Switch to light mode" : "Switch to dark mode"}
        aria-label={darkMode ? "Switch to light mode" : "Switch to dark mode"}
      >
        {#if darkMode}
          <Sun class="h-3.5 w-3.5 text-amber-400" />
        {:else}
          <Moon class="h-3.5 w-3.5" />
        {/if}
      </button>
    </div>
  </div>

  <!-- Row 2: Secondary Filter Strip -->
  <div class="flex flex-wrap items-center gap-2 border-t border-slate-100 bg-slate-50/70 px-4 py-1.5 dark:border-slate-800/80 dark:bg-slate-950/50">
    <div class="flex items-center gap-1">
      {#each QUICK_EXTENSIONS as ext}
        <button
          type="button"
          onclick={() => onToggleExtension(ext)}
          class="rounded-md px-2 py-0.5 text-[11px] font-medium uppercase border transition {selectedExtension === ext
            ? 'border-indigo-600 bg-indigo-600 text-white shadow-2xs dark:border-indigo-500 dark:bg-indigo-500'
            : 'border-slate-200 bg-white text-slate-600 hover:border-slate-300 hover:bg-slate-50 dark:border-slate-700/80 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-slate-600 dark:hover:bg-slate-800'}"
        >
          {ext}
        </button>
      {/each}
    </div>

    <div class="h-4 w-px bg-slate-200 dark:bg-slate-800"></div>

    <select
      bind:value={dateFilter}
      onchange={onDateFilterChange}
      class="rounded-md border border-slate-200 bg-white px-2 py-0.5 text-[11px] font-medium text-slate-600 outline-none transition hover:border-slate-300 dark:border-slate-700/80 dark:bg-slate-900 dark:text-slate-300 dark:hover:border-slate-600"
      title="Filter by modified date"
    >
      <option value="any">Any time</option>
      <option value="7d">Past 7 days</option>
      <option value="30d">Past 30 days</option>
      <option value="year">This year</option>
    </select>

    <div class="inline-flex rounded-md border border-slate-200 bg-slate-100/80 p-0.5 text-[11px] font-medium dark:border-slate-800 dark:bg-slate-900">
      {#each SOURCE_KIND_TABS as tab}
        <button
          type="button"
          onclick={() => onSelectSourceKind(tab.value)}
          class="rounded px-2 py-0.5 transition {sourceKindFilter === tab.value
            ? 'bg-white text-indigo-700 shadow-2xs dark:bg-slate-800 dark:text-indigo-300'
            : 'text-slate-500 hover:text-slate-800 dark:text-slate-400 dark:hover:text-slate-200'}"
        >
          {tab.label}
        </button>
      {/each}
    </div>

    <div class="ml-auto flex items-center gap-1.5">
      <select
        bind:value={searchMode}
        onchange={onSearchModeChange}
        class="rounded-md border border-indigo-200 bg-indigo-50/70 px-2 py-0.5 text-[11px] font-medium text-indigo-700 outline-none transition hover:bg-indigo-50 dark:border-indigo-800/80 dark:bg-indigo-950/60 dark:text-indigo-300 dark:hover:bg-indigo-950"
        title="Search ranking mode"
      >
        <option value="hybrid">Hybrid (BM25 + Vector)</option>
        <option value="keyword">Keyword + Fuzzy</option>
        <option value="semantic">Semantic Vectors</option>
      </select>

      <button
        type="button"
        onclick={onToggleFuzzy}
        class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-[11px] font-medium border transition {fuzzy
          ? 'border-indigo-200 bg-indigo-50 text-indigo-700 dark:border-indigo-800/80 dark:bg-indigo-950/60 dark:text-indigo-300'
          : 'border-slate-200 bg-white text-slate-500 hover:bg-slate-50 dark:border-slate-700/80 dark:bg-slate-900 dark:text-slate-400 dark:hover:bg-slate-800'}"
        title="Toggle typo-tolerant fuzzy search"
      >
        <Sparkles class="h-3 w-3" />
        Fuzzy
      </button>
    </div>
  </div>
</header>
