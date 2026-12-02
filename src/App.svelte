<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import {
    Search,
    Folder,
    Cloud,
    FileText,
    SlidersHorizontal,
    RefreshCw,
    ExternalLink,
    Copy,
    FolderOpen,
  } from "lucide-svelte";
  import type { SourceInfo, SearchHit, SystemStatus } from "./lib/types";

  let query = $state("");
  let sources = $state<SourceInfo[]>([]);
  let results = $state<SearchHit[]>([]);
  let selectedHit = $state<SearchHit | null>(null);
  let status = $state<SystemStatus | null>(null);
  let activeFilters = $state<string[]>([]);
  let loading = $state(false);
  let errorMsg = $state<string | null>(null);

  async function refreshStatus() {
    try {
      status = await invoke<SystemStatus>("get_system_status");
      sources = await invoke<SourceInfo[]>("list_sources");
    } catch (err) {
      errorMsg = String(err);
    }
  }

  onMount(() => {
    refreshStatus();
  });
</script>

<div class="flex h-screen flex-col bg-slate-50 text-slate-900">
  <!-- Top Search Bar & Filter Chips -->
  <header class="flex items-center gap-3 border-b border-slate-200 bg-white px-4 py-2.5">
    <div class="relative flex-1 max-w-2xl">
      <Search class="pointer-events-none absolute left-3 top-1/2 h-4 w-4 -translate-y-1/2 text-slate-400" />
      <input
        type="text"
        bind:value={query}
        placeholder="Search documents across all sources..."
        class="w-full rounded-lg border border-slate-200 bg-slate-50 py-1.5 pl-9 pr-3 text-sm outline-none transition focus:border-blue-500 focus:bg-white focus:ring-2 focus:ring-blue-100"
      />
    </div>

    <div class="flex items-center gap-1.5">
      {#each activeFilters as filter}
        <span class="rounded-full bg-blue-50 px-2.5 py-1 text-xs font-medium text-blue-700 border border-blue-200">
          {filter}
        </span>
      {/each}
      <button
        type="button"
        class="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
      >
        <SlidersHorizontal class="h-3.5 w-3.5" />
        Filter
      </button>
      <button
        type="button"
        onclick={refreshStatus}
        class="inline-flex items-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
        title="Refresh status"
      >
        <RefreshCw class="h-3.5 w-3.5 {loading ? 'animate-spin' : ''}" />
        Sync
      </button>
    </div>
  </header>

  {#if errorMsg}
    <div class="border-b border-amber-200 bg-amber-50 px-4 py-1.5 text-xs text-amber-800">
      Backend notice: {errorMsg}
    </div>
  {/if}

  <!-- 3-Pane Main Workspace -->
  <main class="grid flex-1 min-h-0 grid-cols-[240px_1fr_320px]">
    <!-- Left Sidebar: Sources -->
    <aside class="flex flex-col border-r border-slate-200 bg-slate-50/70 p-3 overflow-y-auto">
      <div class="mb-2 flex items-center justify-between px-1">
        <span class="text-xs font-semibold uppercase tracking-wider text-slate-500">Sources</span>
      </div>

      {#if sources.length === 0}
        <div class="rounded-lg border border-dashed border-slate-300 bg-white p-3 text-xs text-slate-500">
          No sources configured yet. Local Filesystem & Box connectors will appear here.
        </div>
      {:else}
        <ul class="space-y-1">
          {#each sources as source}
            <li class="flex items-center gap-2 rounded-md px-2 py-1.5 text-sm text-slate-700 hover:bg-slate-200/60 cursor-pointer">
              {#if source.kind === "local_fs"}
                <Folder class="h-4 w-4 text-amber-500 shrink-0" />
              {:else}
                <Cloud class="h-4 w-4 text-blue-500 shrink-0" />
              {/if}
              <span class="truncate">{source.name}</span>
            </li>
          {/each}
        </ul>
      {/if}
    </aside>

    <!-- Center Pane: Results / Explorer -->
    <section class="flex flex-col border-r border-slate-200 bg-white overflow-y-auto">
      <div class="flex items-center justify-between border-b border-slate-100 px-4 py-2 text-xs text-slate-500">
        <span class="font-medium text-slate-700">Results</span>
        <span>{results.length} documents</span>
      </div>

      {#if results.length === 0}
        <div class="flex flex-1 flex-col items-center justify-center p-8 text-center text-slate-400">
          <FileText class="mb-2 h-10 w-10 text-slate-300" />
          <p class="text-sm font-medium text-slate-600">Unified Search Ready</p>
          <p class="mt-1 max-w-sm text-xs text-slate-500">
            Architecture initialized. Next up: Local Filesystem Connector (Step 2) to index your folders.
          </p>
        </div>
      {:else}
        <ul class="divide-y divide-slate-100">
          {#each results as hit}
            <li>
              <button
                type="button"
                onclick={() => (selectedHit = hit)}
                class="flex w-full items-start justify-between gap-3 px-4 py-3 text-left transition hover:bg-slate-50 {selectedHit?.document.id === hit.document.id ? 'bg-blue-50/70' : ''}"
              >
                <div class="min-w-0">
                  <p class="truncate text-sm font-medium text-slate-900">{hit.document.name}</p>
                  <p class="truncate text-xs text-slate-500">{hit.document.path}</p>
                </div>
                <span class="shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-xs font-medium text-slate-600">
                  {Math.round(hit.score * 100)}%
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

      {#if selectedHit}
        <div class="flex flex-1 flex-col gap-3">
          <div class="rounded-lg border border-slate-200 bg-white p-3">
            <h2 class="text-sm font-semibold text-slate-900 break-words">{selectedHit.document.name}</h2>
            <p class="mt-1 text-xs text-slate-500 break-all">{selectedHit.document.path}</p>
          </div>
          <div class="flex items-center gap-2 text-xs">
            <button type="button" class="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-slate-700 hover:bg-slate-50">
              <ExternalLink class="h-3.5 w-3.5" /> Open
            </button>
            <button type="button" class="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-slate-700 hover:bg-slate-50">
              <Copy class="h-3.5 w-3.5" /> Copy Path
            </button>
            <button type="button" class="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-slate-700 hover:bg-slate-50">
              <FolderOpen class="h-3.5 w-3.5" /> Reveal
            </button>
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
        &middot; Indexed: <strong class="text-slate-700">{status.indexed_count}</strong>
      {:else}
        Connecting to Rust backend...
      {/if}
    </div>
    <div class="text-slate-400">Tauri 2.0 &middot; Svelte 5 &middot; SQLite &middot; Tantivy</div>
  </footer>
</div>
