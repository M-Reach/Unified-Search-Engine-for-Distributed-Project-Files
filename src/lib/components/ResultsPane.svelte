<script lang="ts">
  import { Search, FileText } from "lucide-svelte";
  import { formatBytes, formatDate, sourceKindLabel } from "../format";
  import type { DocumentRecord, SearchHit } from "../types";

  interface Props {
    isSearchMode: boolean;
    query: string;
    searchHits: SearchHit[];
    documents: DocumentRecord[];
    hasSources: boolean;
    selectedDocId: string | null;
    hasMore: boolean;
    loadingMore: boolean;
    onSelectDoc: (doc: DocumentRecord) => void;
    onLoadMore: () => void;
  }

  let {
    isSearchMode,
    query,
    searchHits,
    documents,
    hasSources,
    selectedDocId,
    hasMore,
    loadingMore,
    onSelectDoc,
    onLoadMore,
  }: Props = $props();
</script>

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
              onclick={() => onSelectDoc(hit.document)}
              class="flex w-full items-start justify-between gap-3 px-4 py-3 text-left transition hover:bg-slate-50 {selectedDocId === hit.document.id ? 'bg-blue-50/70' : ''}"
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
        {!hasSources ? "No Folders Connected" : "No Matching Documents"}
      </p>
      <p class="mt-1 max-w-sm text-xs text-slate-500">
        {!hasSources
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
            onclick={() => onSelectDoc(doc)}
            class="flex w-full items-start justify-between gap-3 px-4 py-2.5 text-left transition hover:bg-slate-50 {selectedDocId === doc.id ? 'bg-blue-50/70' : ''}"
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

  {#if hasMore}
    <div class="border-t border-slate-100 p-3 text-center">
      <button
        type="button"
        onclick={onLoadMore}
        disabled={loadingMore}
        class="rounded-md border border-slate-200 bg-slate-50 px-3.5 py-1.5 text-xs font-medium text-slate-600 transition hover:bg-slate-100 disabled:opacity-50"
      >
        {loadingMore ? "Loading..." : "Load more"}
      </button>
    </div>
  {/if}
</section>
