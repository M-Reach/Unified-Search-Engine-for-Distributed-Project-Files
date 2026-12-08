<script lang="ts">
  import { ExternalLink, Copy, Check, FolderOpen } from "lucide-svelte";
  import { formatBytes, formatDate, sourceKindLabel } from "../format";
  import type { DocumentRecord } from "../types";

  interface Props {
    selectedDoc: DocumentRecord | null;
    copied: boolean;
    onOpenDoc: (doc: DocumentRecord) => void;
    onCopyPath: (doc: DocumentRecord) => void;
    onRevealDoc: (doc: DocumentRecord) => void;
  }

  let { selectedDoc, copied, onOpenDoc, onCopyPath, onRevealDoc }: Props = $props();
</script>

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
      Select a document to preview its metadata and extracted content.
    </div>
  {/if}
</aside>
