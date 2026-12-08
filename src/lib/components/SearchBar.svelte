<script lang="ts">
  import { Search, Sparkles, RefreshCw, Smartphone, X } from "lucide-svelte";
  import { QUICK_EXTENSIONS, type DateFilter } from "../format";
  import type { CompanionStatus, SearchMode, SourceKind } from "../types";

  interface Props {
    query: string;
    selectedExtension: string | null;
    dateFilter: DateFilter;
    sourceKindFilter: SourceKind | "all";
    searchMode: SearchMode;
    fuzzy: boolean;
    loading: boolean;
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
  }

  let {
    query = $bindable(),
    selectedExtension,
    dateFilter = $bindable(),
    sourceKindFilter,
    searchMode = $bindable(),
    fuzzy,
    loading,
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
  }: Props = $props();

  const SOURCE_KIND_TABS: Array<{
    value: SourceKind | "all";
    label: string;
    activeColor: string;
  }> = [
    { value: "all", label: "All", activeColor: "text-slate-900" },
    { value: "local_fs", label: "Local", activeColor: "text-slate-900" },
    { value: "box", label: "Box", activeColor: "text-blue-700" },
    { value: "google_drive", label: "GDrive", activeColor: "text-emerald-700" },
    { value: "onedrive", label: "OneDrive", activeColor: "text-sky-700" },
    { value: "imap", label: "Email", activeColor: "text-purple-700" },
    { value: "sftp", label: "NAS", activeColor: "text-teal-700" },
  ];
</script>

<header class="flex flex-wrap items-center gap-2.5 border-b border-slate-200 bg-white px-4 py-2.5">
  <div class="relative flex-1 min-w-[260px] max-w-2xl">
    <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
    <input
      bind:this={inputEl}
      type="text"
      bind:value={query}
      oninput={onQueryInput}
      placeholder="Full-text search across all documents... (Ctrl+K)"
      class="w-full rounded-lg border border-slate-200 bg-slate-50 py-1.5 pl-9 pr-8 text-sm outline-none transition focus:border-blue-500 focus:bg-white focus:ring-2 focus:ring-blue-100"
    />
    {#if query}
      <button
        type="button"
        onclick={onClearSearch}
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
        onclick={() => onToggleExtension(ext)}
        class="rounded-full px-2.5 py-1 text-xs font-medium uppercase border transition {selectedExtension === ext
          ? 'bg-blue-600 text-white border-blue-600'
          : 'bg-white text-slate-600 border-slate-200 hover:bg-slate-50'}"
      >
        {ext}
      </button>
    {/each}

    <select
      bind:value={dateFilter}
      onchange={onDateFilterChange}
      class="rounded-lg border border-slate-200 bg-white px-2 py-1 text-xs font-medium text-slate-600 outline-none hover:bg-slate-50"
      title="Filter by modified date"
    >
      <option value="any">Any time</option>
      <option value="7d">Past 7 days</option>
      <option value="30d">Past 30 days</option>
      <option value="year">This year</option>
    </select>

    <div class="inline-flex rounded-lg border border-slate-200 bg-slate-50 p-0.5 text-xs font-medium">
      {#each SOURCE_KIND_TABS as tab}
        <button
          type="button"
          onclick={() => onSelectSourceKind(tab.value)}
          class="rounded-md px-2 py-0.5 transition {sourceKindFilter === tab.value
            ? `bg-white ${tab.activeColor} shadow-xs`
            : 'text-slate-500 hover:text-slate-700'}"
        >
          {tab.label}
        </button>
      {/each}
    </div>

    <select
      bind:value={searchMode}
      onchange={onSearchModeChange}
      class="rounded-lg border border-indigo-200 bg-indigo-50/70 px-2 py-1 text-xs font-medium text-indigo-700 outline-none hover:bg-indigo-50"
      title="Search ranking mode"
    >
      <option value="hybrid">Hybrid (BM25 + Vector)</option>
      <option value="keyword">Keyword + Fuzzy</option>
      <option value="semantic">Semantic Vectors</option>
    </select>

    <button
      type="button"
      onclick={onToggleFuzzy}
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
      onclick={onSyncAll}
      disabled={loading}
      class="ml-1 inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50 disabled:opacity-50"
      title="Re-scan all sources"
    >
      <RefreshCw class="h-3.5 w-3.5 {loading ? 'animate-spin' : ''}" />
      Sync
    </button>

    <button
      type="button"
      onclick={onOpenMobileModal}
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
