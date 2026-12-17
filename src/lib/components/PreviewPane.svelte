<script lang="ts">
  import {
    ExternalLink,
    Copy,
    Check,
    FolderOpen,
    Eye,
    FileText,
    Maximize2,
    X,
    RefreshCw,
  } from "lucide-svelte";
  import { api } from "../api";
  import { formatBytes, formatDate, sourceKindLabel } from "../format";
  import { base64ToBlobUrl, formatJsonPreview, parseCsvPreview } from "../preview";
  import type { DocumentPreview, DocumentRecord } from "../types";
  import BrandLogo from "./BrandLogo.svelte";

  interface Props {
    selectedDoc: DocumentRecord | null;
    copied: boolean;
    onOpenDoc: (doc: DocumentRecord) => void;
    onCopyPath: (doc: DocumentRecord) => void;
    onRevealDoc: (doc: DocumentRecord) => void;
  }

  let { selectedDoc, copied, onOpenDoc, onCopyPath, onRevealDoc }: Props = $props();

  let activeTab = $state<"visual" | "text">("visual");
  let preview = $state<DocumentPreview | null>(null);
  let previewLoading = $state(false);
  let previewError = $state<string | null>(null);
  let blobUrl = $state<string | null>(null);
  let expanded = $state(false);

  let csvRows = $derived(
    preview?.kind === "text" && preview.format === "csv"
      ? parseCsvPreview(preview.content, 100)
      : []
  );

  let formattedText = $derived(
    preview?.kind === "text"
      ? preview.format === "json"
        ? formatJsonPreview(preview.content)
        : preview.content
      : ""
  );

  $effect(() => {
    const docId = selectedDoc?.id;
    const hasExtractedText = Boolean(selectedDoc?.text_preview);
    let cancelled = false;

    preview = null;
    previewError = null;
    expanded = false;

    if (!docId) {
      previewLoading = false;
      return;
    }

    previewLoading = true;
    api
      .getDocumentPreview(docId)
      .then((res) => {
        if (cancelled) return;
        preview = res;
        activeTab = res.kind === "unsupported" && hasExtractedText ? "text" : "visual";
      })
      .catch((err) => {
        if (cancelled) return;
        previewError = String(err);
        activeTab = hasExtractedText ? "text" : "visual";
      })
      .finally(() => {
        if (!cancelled) previewLoading = false;
      });

    return () => {
      cancelled = true;
    };
  });

  $effect(() => {
    let url: string | null = null;
    if (preview?.kind === "pdf") {
      url = base64ToBlobUrl(preview.data_base64, "application/pdf");
    } else if (preview?.kind === "image") {
      url = base64ToBlobUrl(preview.data_base64, preview.mime_type);
    }
    blobUrl = url;

    return () => {
      if (url) URL.revokeObjectURL(url);
    };
  });
</script>

{#snippet visualPreviewBody(isModal: boolean)}
  {#if previewLoading}
    <div class="flex flex-1 items-center justify-center gap-2 text-xs text-slate-400">
      <RefreshCw class="h-3.5 w-3.5 animate-spin text-indigo-500" />
      Loading preview...
    </div>
  {:else if previewError}
    <p class="text-xs text-red-600 dark:text-red-400">{previewError}</p>
  {:else if preview?.kind === "image" && blobUrl}
    <div class="flex flex-1 min-h-0 items-center justify-center overflow-auto rounded bg-slate-100/80 p-2 dark:bg-slate-950/70">
      <img
        src={blobUrl}
        alt={selectedDoc?.name ?? "Image preview"}
        class="{isModal ? 'max-h-full max-w-full' : 'max-h-[420px] max-w-full'} rounded object-contain shadow-xs"
      />
    </div>
  {:else if preview?.kind === "pdf" && blobUrl}
    <iframe
      src={blobUrl}
      title={selectedDoc?.name ?? "PDF preview"}
      class="flex-1 w-full {isModal ? 'min-h-0' : 'min-h-[380px]'} rounded border border-slate-200 bg-white dark:border-slate-700"
    ></iframe>
  {:else if preview?.kind === "text" && preview.format === "csv" && csvRows.length > 0}
    <div class="flex-1 min-h-0 overflow-auto rounded border border-slate-200 dark:border-slate-700">
      <table class="w-full border-collapse text-left text-[11px]">
        <thead class="sticky top-0 bg-slate-100 text-slate-700 dark:bg-slate-800 dark:text-slate-200">
          <tr>
            {#each csvRows[0] as header}
              <th class="border-b border-r border-slate-200 px-2 py-1 font-semibold whitespace-nowrap dark:border-slate-700">
                {header}
              </th>
            {/each}
          </tr>
        </thead>
        <tbody class="divide-y divide-slate-100 bg-white text-slate-700 dark:divide-slate-800 dark:bg-slate-900 dark:text-slate-300">
          {#each csvRows.slice(1) as row}
            <tr class="hover:bg-slate-50 dark:hover:bg-slate-800/60">
              {#each row as cell}
                <td class="border-r border-slate-100 px-2 py-1 whitespace-nowrap dark:border-slate-800">
                  {cell}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if preview?.kind === "text"}
    <div class="flex flex-1 min-h-0 flex-col">
      {#if preview.truncated}
        <p class="mb-1.5 rounded bg-amber-50 px-2 py-1 text-[11px] text-amber-700 dark:bg-amber-950/60 dark:text-amber-300">
          Showing first 256 KB of file. Click Open to view the full file.
        </p>
      {/if}
      <pre class="flex-1 overflow-auto whitespace-pre-wrap break-words rounded bg-slate-50 p-2.5 font-mono text-[11px] leading-relaxed text-slate-700 dark:bg-slate-950/70 dark:text-slate-300">{formattedText}</pre>
    </div>
  {:else if preview?.kind === "unsupported"}
    <p class="text-xs text-slate-400 dark:text-slate-500">{preview.reason}</p>
  {:else}
    <p class="text-xs text-slate-400 dark:text-slate-500">No visual preview available.</p>
  {/if}
{/snippet}

<aside class="flex flex-col bg-slate-50/60 p-4 overflow-y-auto dark:bg-slate-900/40">
  <div class="mb-3 text-[11px] font-semibold uppercase tracking-wider text-slate-400 dark:text-slate-500">
    Preview
  </div>

  {#if selectedDoc}
    <div class="flex flex-1 min-h-0 flex-col gap-3">
      <div class="rounded-xl border border-slate-200 bg-white p-3.5 shadow-2xs dark:border-slate-800 dark:bg-slate-900">
        <h2 class="text-sm font-semibold text-slate-900 break-words dark:text-slate-100">
          {selectedDoc.name}
        </h2>
        <p class="mt-1 text-xs text-slate-500 break-all dark:text-slate-400">{selectedDoc.path}</p>

        <dl class="mt-3 grid grid-cols-[90px_1fr] gap-y-1.5 text-xs border-t border-slate-100 pt-3 dark:border-slate-800">
          <dt class="text-slate-400 dark:text-slate-500">Source</dt>
          <dd class="font-medium text-slate-700 dark:text-slate-200">
            {sourceKindLabel(selectedDoc.source_kind)}
          </dd>

          <dt class="text-slate-400 dark:text-slate-500">Type</dt>
          <dd class="text-slate-700 dark:text-slate-300">
            {selectedDoc.mime_type ?? selectedDoc.extension ?? "Unknown"}
          </dd>

          <dt class="text-slate-400 dark:text-slate-500">Size</dt>
          <dd class="text-slate-700 dark:text-slate-300">{formatBytes(selectedDoc.size_bytes)}</dd>

          <dt class="text-slate-400 dark:text-slate-500">Modified</dt>
          <dd class="text-slate-700 dark:text-slate-300">{formatDate(selectedDoc.modified_at)}</dd>

          <dt class="text-slate-400 dark:text-slate-500">Index</dt>
          <dd class="capitalize text-slate-700 dark:text-slate-300">{selectedDoc.index_status}</dd>
        </dl>
      </div>

      <div class="flex flex-wrap items-center gap-2 text-xs">
        {#if selectedDoc.source_kind === "local_fs" || selectedDoc.source_kind === "box" || selectedDoc.source_kind === "google_drive" || selectedDoc.source_kind === "onedrive"}
          <button
            type="button"
            onclick={() => selectedDoc && onOpenDoc(selectedDoc)}
            class="inline-flex items-center gap-1 rounded-lg bg-indigo-600 px-2.5 py-1.5 font-medium text-white shadow-2xs transition hover:bg-indigo-700 dark:bg-indigo-500 dark:hover:bg-indigo-600"
          >
            <ExternalLink class="h-3.5 w-3.5" />
            {selectedDoc.source_kind === "local_fs"
              ? "Open"
              : `Open in ${sourceKindLabel(selectedDoc.source_kind)}`}
          </button>
        {/if}
        <button
          type="button"
          onclick={() => selectedDoc && onCopyPath(selectedDoc)}
          class="inline-flex items-center gap-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-medium text-slate-700 transition hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
        >
          {#if copied}
            <Check class="h-3.5 w-3.5 text-emerald-500" /> Copied
          {:else}
            <Copy class="h-3.5 w-3.5" /> Copy Path
          {/if}
        </button>
        {#if selectedDoc.source_kind === "local_fs"}
          <button
            type="button"
            onclick={() => selectedDoc && onRevealDoc(selectedDoc)}
            class="inline-flex items-center gap-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1.5 font-medium text-slate-700 transition hover:bg-slate-50 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-200 dark:hover:bg-slate-700"
          >
            <FolderOpen class="h-3.5 w-3.5" /> Show in Explorer
          </button>
        {/if}
      </div>

      <div class="flex flex-1 min-h-0 flex-col rounded-xl border border-slate-200 bg-white p-3.5 shadow-2xs dark:border-slate-800 dark:bg-slate-900">
        <div class="mb-2.5 flex items-center justify-between gap-2">
          <div class="inline-flex rounded-lg bg-slate-100 p-0.5 text-[11px] font-medium dark:bg-slate-800">
            <button
              type="button"
              onclick={() => (activeTab = "visual")}
              class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 transition {activeTab === 'visual'
                ? 'bg-white text-slate-900 shadow-2xs dark:bg-slate-700 dark:text-slate-100'
                : 'text-slate-500 hover:text-slate-700 dark:text-slate-400 dark:hover:text-slate-200'}"
            >
              <Eye class="h-3 w-3" />
              File Preview
            </button>
            <button
              type="button"
              onclick={() => (activeTab = "text")}
              class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 transition {activeTab === 'text'
                ? 'bg-white text-slate-900 shadow-2xs dark:bg-slate-700 dark:text-slate-100'
                : 'text-slate-500 hover:text-slate-700 dark:text-slate-400 dark:hover:text-slate-200'}"
            >
              <FileText class="h-3 w-3" />
              Extracted Text
            </button>
          </div>

          <div class="flex items-center gap-1.5">
            {#if activeTab === "text" && selectedDoc.text_preview}
              <span class="text-[10px] text-slate-400 dark:text-slate-500">
                {selectedDoc.text_preview.length.toLocaleString()} chars
              </span>
            {:else if activeTab === "visual" && preview && preview.kind !== "unsupported"}
              <button
                type="button"
                onclick={() => (expanded = true)}
                class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
                title="Expand preview"
              >
                <Maximize2 class="h-3.5 w-3.5" />
              </button>
            {/if}
          </div>
        </div>

        {#if activeTab === "visual"}
          {@render visualPreviewBody(false)}
        {:else if selectedDoc.text_preview}
          <pre class="flex-1 overflow-y-auto whitespace-pre-wrap break-words font-sans text-xs leading-relaxed text-slate-700 dark:text-slate-300">{selectedDoc.text_preview}</pre>
        {:else if selectedDoc.index_status === "pending"}
          <p class="text-xs text-slate-400 dark:text-slate-500">
            Extracting &amp; indexing text in the background...
          </p>
        {:else if selectedDoc.index_status === "skipped"}
          <p class="text-xs text-slate-400 dark:text-slate-500">
            Binary or media file — indexed by filename only.
          </p>
        {:else if selectedDoc.index_status === "failed"}
          <p class="text-xs text-red-600 dark:text-red-400">
            Extraction failed: {selectedDoc.error_message ?? "Unknown error"}
          </p>
        {:else}
          <p class="text-xs text-slate-400 dark:text-slate-500">
            No text content extracted from this file.
          </p>
        {/if}
      </div>
    </div>
  {:else}
    <div class="flex flex-1 flex-col items-center justify-center rounded-xl border border-dashed border-slate-200 bg-white/60 p-6 text-center dark:border-slate-800 dark:bg-slate-900/40">
      <BrandLogo size="lg" />
      <p class="mt-3 text-sm font-semibold text-slate-800 dark:text-slate-200">
        Unified Search Preview
      </p>
      <p class="mt-1 max-w-[230px] text-xs text-slate-500 dark:text-slate-400">
        Select any document to inspect its PDF, image, table, code, or extracted text.
      </p>
      <div class="mt-5 space-y-1.5 text-[11px] text-slate-500 dark:text-slate-400">
        <div class="flex items-center justify-center gap-2">
          <kbd class="rounded border border-slate-200 bg-white px-1.5 py-0.5 font-mono text-[10px] text-slate-600 shadow-2xs dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300">
            Ctrl K
          </kbd>
          <span>Focus search</span>
        </div>
        <div class="flex items-center justify-center gap-2">
          <kbd class="rounded border border-slate-200 bg-white px-1.5 py-0.5 font-mono text-[10px] text-slate-600 shadow-2xs dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300">
            ↑ / ↓
          </kbd>
          <span>Navigate documents</span>
        </div>
        <div class="flex items-center justify-center gap-2">
          <kbd class="rounded border border-slate-200 bg-white px-1.5 py-0.5 font-mono text-[10px] text-slate-600 shadow-2xs dark:border-slate-700 dark:bg-slate-800 dark:text-slate-300">
            Esc
          </kbd>
          <span>Clear search or close</span>
        </div>
      </div>
    </div>
  {/if}
</aside>

{#if expanded && selectedDoc}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/70 p-6 backdrop-blur-xs">
    <div class="flex h-[90vh] w-[90vw] max-w-6xl flex-col rounded-xl border border-slate-200 bg-white p-4 shadow-2xl dark:border-slate-800 dark:bg-slate-900">
      <div class="mb-3 flex items-center justify-between border-b border-slate-100 pb-2.5 dark:border-slate-800">
        <div class="min-w-0">
          <h3 class="truncate text-sm font-semibold text-slate-900 dark:text-slate-100">
            {selectedDoc.name}
          </h3>
          <p class="truncate text-[11px] text-slate-500 dark:text-slate-400">{selectedDoc.path}</p>
        </div>
        <button
          type="button"
          onclick={() => (expanded = false)}
          class="ml-3 rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700 dark:hover:bg-slate-800 dark:hover:text-slate-200"
          title="Close preview"
        >
          <X class="h-4 w-4" />
        </button>
      </div>
      <div class="flex flex-1 min-h-0 flex-col">
        {@render visualPreviewBody(true)}
      </div>
    </div>
  </div>
{/if}
