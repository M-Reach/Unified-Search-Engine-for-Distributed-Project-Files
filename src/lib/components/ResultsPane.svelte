<script lang="ts">
  import {
    Search,
    FileText,
    FileSpreadsheet,
    FileCode,
    Image,
    Box,
    Mail,
    File,
  } from "lucide-svelte";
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

  function fileBadgeStyle(ext: string | null): {
    kind: "pdf" | "sheet" | "doc" | "bim" | "image" | "code" | "mail" | "other";
    bg: string;
  } {
    const e = (ext ?? "").toLowerCase();
    if (e === "pdf") {
      return {
        kind: "pdf",
        bg: "bg-rose-50 text-rose-600 dark:bg-rose-950/60 dark:text-rose-400",
      };
    }
    if (["xls", "xlsx", "xlsm", "ods", "csv", "tsv"].includes(e)) {
      return {
        kind: "sheet",
        bg: "bg-emerald-50 text-emerald-600 dark:bg-emerald-950/60 dark:text-emerald-400",
      };
    }
    if (["doc", "docx", "odt", "rtf", "ppt", "pptx"].includes(e)) {
      return {
        kind: "doc",
        bg: "bg-blue-50 text-blue-600 dark:bg-blue-950/60 dark:text-blue-400",
      };
    }
    if (["ifc", "ids", "bcf"].includes(e)) {
      return {
        kind: "bim",
        bg: "bg-violet-50 text-violet-600 dark:bg-violet-950/60 dark:text-violet-400",
      };
    }
    if (["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"].includes(e)) {
      return {
        kind: "image",
        bg: "bg-amber-50 text-amber-600 dark:bg-amber-950/60 dark:text-amber-400",
      };
    }
    if (e === "eml") {
      return {
        kind: "mail",
        bg: "bg-purple-50 text-purple-600 dark:bg-purple-950/60 dark:text-purple-400",
      };
    }
    if (
      ["json", "xml", "yaml", "yml", "toml", "md", "rs", "ts", "js", "py", "sql", "html"].includes(
        e
      )
    ) {
      return {
        kind: "code",
        bg: "bg-sky-50 text-sky-600 dark:bg-sky-950/60 dark:text-sky-400",
      };
    }
    return {
      kind: "other",
      bg: "bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400",
    };
  }
</script>

{#snippet fileIcon(ext: string | null)}
  {@const badge = fileBadgeStyle(ext)}
  <span class="mt-0.5 inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-lg {badge.bg}">
    {#if badge.kind === "sheet"}
      <FileSpreadsheet class="h-3.5 w-3.5" />
    {:else if badge.kind === "bim"}
      <Box class="h-3.5 w-3.5" />
    {:else if badge.kind === "image"}
      <Image class="h-3.5 w-3.5" />
    {:else if badge.kind === "code"}
      <FileCode class="h-3.5 w-3.5" />
    {:else if badge.kind === "mail"}
      <Mail class="h-3.5 w-3.5" />
    {:else if badge.kind === "pdf" || badge.kind === "doc"}
      <FileText class="h-3.5 w-3.5" />
    {:else}
      <File class="h-3.5 w-3.5" />
    {/if}
  </span>
{/snippet}

<section class="flex flex-col border-r border-slate-200 bg-white overflow-y-auto dark:border-slate-800 dark:bg-slate-950">
  <div class="sticky top-0 z-10 flex items-center justify-between border-b border-slate-100 bg-white/95 px-4 py-2 text-xs text-slate-500 backdrop-blur-xs dark:border-slate-800/80 dark:bg-slate-950/95 dark:text-slate-400">
    <span class="font-medium text-slate-700 dark:text-slate-200">
      {isSearchMode ? `Search Results for "${query.trim()}"` : "Documents"}
    </span>
    <span class="tabular-nums">
      {isSearchMode ? `${searchHits.length} matches` : `${documents.length} shown`}
    </span>
  </div>

  {#if isSearchMode}
    {#if searchHits.length === 0}
      <div class="flex flex-1 flex-col items-center justify-center p-8 text-center text-slate-400">
        <Search class="mb-2 h-10 w-10 text-slate-300 dark:text-slate-700" />
        <p class="text-sm font-medium text-slate-600 dark:text-slate-300">No Full-Text Matches</p>
        <p class="mt-1 max-w-sm text-xs text-slate-500 dark:text-slate-400">
          Try different keywords, enable Fuzzy search, or clear active file type/date filters.
        </p>
      </div>
    {:else}
      <ul class="divide-y divide-slate-100 dark:divide-slate-800/70">
        {#each searchHits as hit}
          {@const active = selectedDocId === hit.document.id}
          <li>
            <button
              type="button"
              onclick={() => onSelectDoc(hit.document)}
              class="flex w-full items-start justify-between gap-3 border-l-2 px-4 py-3 text-left transition {active
                ? 'border-indigo-600 bg-indigo-50/60 dark:border-indigo-400 dark:bg-indigo-950/40'
                : 'border-transparent hover:bg-slate-50 dark:hover:bg-slate-900/70'}"
            >
              <div class="flex min-w-0 flex-1 items-start gap-2.5">
                {@render fileIcon(hit.document.extension)}
                <div class="min-w-0 flex-1">
                  <div class="flex items-center gap-2">
                    <span class="truncate text-sm font-medium text-slate-900 dark:text-slate-100">
                      {hit.document.name}
                    </span>
                    {#if hit.document.extension}
                      <span class="shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-slate-600 dark:bg-slate-800 dark:text-slate-400">
                        {hit.document.extension}
                      </span>
                    {/if}
                  </div>
                  <p class="mt-0.5 truncate text-xs text-slate-500 dark:text-slate-400">
                    {sourceKindLabel(hit.document.source_kind)} &middot; {formatBytes(hit.document.size_bytes)} &middot; {formatDate(hit.document.modified_at)}
                  </p>
                  {#if hit.snippet}
                    <p class="mt-1.5 line-clamp-2 text-xs leading-relaxed text-slate-600 dark:text-slate-300 [&>b]:rounded [&>b]:bg-amber-100 [&>b]:px-0.5 [&>b]:font-semibold [&>b]:text-slate-900 dark:[&>b]:bg-amber-500/25 dark:[&>b]:text-amber-200">
                      {@html hit.snippet}
                    </p>
                  {/if}
                </div>
              </div>
              <span class="shrink-0 rounded-full bg-indigo-50 px-2 py-0.5 text-xs font-semibold tabular-nums text-indigo-700 dark:bg-indigo-950/80 dark:text-indigo-300">
                {Math.round(hit.score * 100)}%
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {:else if documents.length === 0}
    <div class="flex flex-1 flex-col items-center justify-center p-8 text-center text-slate-400">
      <FileText class="mb-2 h-10 w-10 text-slate-300 dark:text-slate-700" />
      <p class="text-sm font-medium text-slate-600 dark:text-slate-300">
        {!hasSources ? "No Sources Connected" : "No Matching Documents"}
      </p>
      <p class="mt-1 max-w-sm text-xs text-slate-500 dark:text-slate-400">
        {!hasSources
          ? "Connect a local folder or cloud drive from the sidebar to start indexing."
          : "Try clearing the active file type or source filter."}
      </p>
    </div>
  {:else}
    <ul class="divide-y divide-slate-100 dark:divide-slate-800/70">
      {#each documents as doc}
        {@const active = selectedDocId === doc.id}
        <li>
          <button
            type="button"
            onclick={() => onSelectDoc(doc)}
            class="flex w-full items-start justify-between gap-3 border-l-2 px-4 py-2.5 text-left transition {active
              ? 'border-indigo-600 bg-indigo-50/60 dark:border-indigo-400 dark:bg-indigo-950/40'
              : 'border-transparent hover:bg-slate-50 dark:hover:bg-slate-900/70'}"
          >
            <div class="flex min-w-0 flex-1 items-start gap-2.5">
              {@render fileIcon(doc.extension)}
              <div class="min-w-0 flex-1">
                <div class="flex items-center gap-2">
                  <span class="truncate text-sm font-medium text-slate-900 dark:text-slate-100">
                    {doc.name}
                  </span>
                  {#if doc.extension}
                    <span class="shrink-0 rounded bg-slate-100 px-1.5 py-0.5 text-[10px] font-semibold uppercase text-slate-600 dark:bg-slate-800 dark:text-slate-400">
                      {doc.extension}
                    </span>
                  {/if}
                </div>
                <p class="mt-0.5 truncate text-xs text-slate-500 dark:text-slate-400">
                  {sourceKindLabel(doc.source_kind)} &middot; {formatBytes(doc.size_bytes)} &middot; {formatDate(doc.modified_at)}
                </p>
              </div>
            </div>
            <span class="shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium {doc.index_status === 'indexed'
              ? 'bg-emerald-50 text-emerald-700 dark:bg-emerald-950/70 dark:text-emerald-300'
              : doc.index_status === 'failed'
                ? 'bg-red-50 text-red-700 dark:bg-red-950/70 dark:text-red-300'
                : 'bg-slate-100 text-slate-500 dark:bg-slate-800 dark:text-slate-400'}">
              {doc.index_status}
            </span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if hasMore}
    <div class="border-t border-slate-100 p-3 text-center dark:border-slate-800">
      <button
        type="button"
        onclick={onLoadMore}
        disabled={loadingMore}
        class="rounded-lg border border-slate-200 bg-slate-50 px-3.5 py-1.5 text-xs font-medium text-slate-600 transition hover:bg-slate-100 disabled:opacity-50 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300 dark:hover:bg-slate-800"
      >
        {loadingMore ? "Loading..." : "Load more"}
      </button>
    </div>
  {/if}
</section>
