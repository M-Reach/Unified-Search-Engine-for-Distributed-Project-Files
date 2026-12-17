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
      <RefreshCw class="h-3.5 w-3.5 animate-spin" />
      Loading preview...
    </div>
  {:else if previewError}
    <p class="text-xs text-red-600">{previewError}</p>
  {:else if preview?.kind === "image" && blobUrl}
    <div class="flex flex-1 min-h-0 items-center justify-center overflow-auto rounded bg-slate-100/80 p-2">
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
      class="flex-1 w-full {isModal ? 'min-h-0' : 'min-h-[380px]'} rounded border border-slate-200 bg-white"
    ></iframe>
  {:else if preview?.kind === "text" && preview.format === "csv" && csvRows.length > 0}
    <div class="flex-1 min-h-0 overflow-auto rounded border border-slate-200">
      <table class="w-full border-collapse text-left text-[11px]">
        <thead class="sticky top-0 bg-slate-100 text-slate-700">
          <tr>
            {#each csvRows[0] as header}
              <th class="border-b border-r border-slate-200 px-2 py-1 font-semibold whitespace-nowrap">
                {header}
              </th>
            {/each}
          </tr>
        </thead>
        <tbody class="divide-y divide-slate-100 bg-white text-slate-700">
          {#each csvRows.slice(1) as row}
            <tr class="hover:bg-slate-50">
              {#each row as cell}
                <td class="border-r border-slate-100 px-2 py-1 whitespace-nowrap">{cell}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if preview?.kind === "text"}
    <div class="flex flex-1 min-h-0 flex-col">
      {#if preview.truncated}
        <p class="mb-1.5 rounded bg-amber-50 px-2 py-1 text-[11px] text-amber-700">
          Showing first 256 KB of file. Click Open to view the full file.
        </p>
      {/if}
      <pre class="flex-1 overflow-auto whitespace-pre-wrap break-words rounded bg-slate-50 p-2.5 font-mono text-[11px] leading-relaxed text-slate-700">{formattedText}</pre>
    </div>
  {:else if preview?.kind === "unsupported"}
    <p class="text-xs text-slate-400">{preview.reason}</p>
  {:else}
    <p class="text-xs text-slate-400">No visual preview available.</p>
  {/if}
{/snippet}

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
            onclick={() => selectedDoc && onOpenDoc(selectedDoc)}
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
          onclick={() => selectedDoc && onCopyPath(selectedDoc)}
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
            onclick={() => selectedDoc && onRevealDoc(selectedDoc)}
            class="inline-flex items-center gap-1 rounded-md border border-slate-200 bg-white px-2.5 py-1.5 text-slate-700 hover:bg-slate-50"
          >
            <FolderOpen class="h-3.5 w-3.5" /> Show in Explorer
          </button>
        {/if}
      </div>

      <div class="flex flex-1 min-h-0 flex-col rounded-lg border border-slate-200 bg-white p-3.5">
        <div class="mb-2.5 flex items-center justify-between gap-2">
          <div class="inline-flex rounded-md bg-slate-100 p-0.5 text-[11px] font-medium">
            <button
              type="button"
              onclick={() => (activeTab = "visual")}
              class="inline-flex items-center gap-1 rounded px-2 py-0.5 transition {activeTab === 'visual'
                ? 'bg-white text-slate-900 shadow-xs'
                : 'text-slate-500 hover:text-slate-700'}"
            >
              <Eye class="h-3 w-3" />
              File Preview
            </button>
            <button
              type="button"
              onclick={() => (activeTab = "text")}
              class="inline-flex items-center gap-1 rounded px-2 py-0.5 transition {activeTab === 'text'
                ? 'bg-white text-slate-900 shadow-xs'
                : 'text-slate-500 hover:text-slate-700'}"
            >
              <FileText class="h-3 w-3" />
              Extracted Text
            </button>
          </div>

          <div class="flex items-center gap-1.5">
            {#if activeTab === "text" && selectedDoc.text_preview}
              <span class="text-[10px] text-slate-400">
                {selectedDoc.text_preview.length.toLocaleString()} chars
              </span>
            {:else if activeTab === "visual" && preview && preview.kind !== "unsupported"}
              <button
                type="button"
                onclick={() => (expanded = true)}
                class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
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
          <pre class="flex-1 overflow-y-auto whitespace-pre-wrap break-words font-sans text-xs leading-relaxed text-slate-700">{selectedDoc.text_preview}</pre>
        {:else if selectedDoc.index_status === "pending"}
          <p class="text-xs text-slate-400">Extracting &amp; indexing text in the background...</p>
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
      Select a document to preview its metadata and content.
    </div>
  {/if}
</aside>

{#if expanded && selectedDoc}
  <div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/60 p-6">
    <div class="flex h-[90vh] w-[90vw] max-w-6xl flex-col rounded-xl border border-slate-200 bg-white p-4 shadow-2xl">
      <div class="mb-3 flex items-center justify-between border-b border-slate-100 pb-2.5">
        <div class="min-w-0">
          <h3 class="truncate text-sm font-semibold text-slate-900">{selectedDoc.name}</h3>
          <p class="truncate text-[11px] text-slate-500">{selectedDoc.path}</p>
        </div>
        <button
          type="button"
          onclick={() => (expanded = false)}
          class="ml-3 rounded p-1.5 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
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
