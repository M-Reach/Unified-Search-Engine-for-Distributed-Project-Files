<script lang="ts">
  import {
    Folder,
    FolderPlus,
    Cloud,
    Mail,
    Server,
    Layers,
    RefreshCw,
    Trash2,
  } from "lucide-svelte";
  import FolderTree from "../FolderTree.svelte";
  import type { FolderRecord, SourceInfo } from "../types";

  interface Props {
    sources: SourceInfo[];
    folders: FolderRecord[];
    selectedSourceId: string | null;
    selectedFolderId: string | null;
    loading: boolean;
    onAddLocalFolder: () => void;
    onOpenCloudModal: (provider: "box" | "gdrive" | "onedrive") => void;
    onOpenImapModal: () => void;
    onOpenSftpModal: () => void;
    onSelectAllSources: () => void;
    onSelectSource: (sourceId: string) => void;
    onSelectFolder: (sourceId: string, folderId: string) => void;
    onSyncSource: (sourceId: string) => void;
    onRemoveSource: (sourceId: string) => void;
  }

  let {
    sources,
    folders,
    selectedSourceId,
    selectedFolderId,
    loading,
    onAddLocalFolder,
    onOpenCloudModal,
    onOpenImapModal,
    onOpenSftpModal,
    onSelectAllSources,
    onSelectSource,
    onSelectFolder,
    onSyncSource,
    onRemoveSource,
  }: Props = $props();
</script>

<aside class="flex flex-col border-r border-slate-200 bg-slate-50/70 p-3 overflow-y-auto">
  <div class="mb-2 flex items-center justify-between gap-1 px-1">
    <span class="text-xs font-semibold uppercase tracking-wider text-slate-500">Sources</span>
  </div>

  <div class="mb-2 grid grid-cols-2 gap-1">
    <button
      type="button"
      onclick={onAddLocalFolder}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1 rounded-md bg-blue-600 px-1.5 py-1 text-[11px] font-medium text-white hover:bg-blue-700 disabled:opacity-50"
      title="Add local folder"
    >
      <FolderPlus class="h-3.5 w-3.5" />
      Folder
    </button>
    <button
      type="button"
      onclick={() => onOpenCloudModal("box")}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1 rounded-md border border-blue-200 bg-blue-50 px-1.5 py-1 text-[11px] font-medium text-blue-700 hover:bg-blue-100 disabled:opacity-50"
      title="Connect Box Cloud"
    >
      <Cloud class="h-3.5 w-3.5" />
      Box
    </button>
    <button
      type="button"
      onclick={onOpenImapModal}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1 rounded-md border border-purple-200 bg-purple-50 px-1.5 py-1 text-[11px] font-medium text-purple-700 hover:bg-purple-100 disabled:opacity-50"
      title="Connect Email (IMAP)"
    >
      <Mail class="h-3.5 w-3.5" />
      Email
    </button>
    <button
      type="button"
      onclick={onOpenSftpModal}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1 rounded-md border border-teal-200 bg-teal-50 px-1.5 py-1 text-[11px] font-medium text-teal-700 hover:bg-teal-100 disabled:opacity-50"
      title="Connect NAS / SFTP"
    >
      <Server class="h-3.5 w-3.5" />
      NAS/SFTP
    </button>
    <button
      type="button"
      onclick={() => onOpenCloudModal("gdrive")}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1 rounded-md border border-emerald-200 bg-emerald-50 px-1.5 py-1 text-[11px] font-medium text-emerald-700 hover:bg-emerald-100 disabled:opacity-50"
      title="Connect Google Drive"
    >
      <Cloud class="h-3.5 w-3.5" />
      GDrive
    </button>
    <button
      type="button"
      onclick={() => onOpenCloudModal("onedrive")}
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
    onclick={onSelectAllSources}
    class="mb-2 flex items-center gap-2 rounded-md px-2 py-1.5 text-left text-sm transition {selectedSourceId === null
      ? 'bg-blue-50 font-medium text-blue-700'
      : 'text-slate-700 hover:bg-slate-200/60'}"
  >
    <Layers class="h-4 w-4 shrink-0" />
    <span class="truncate">All Sources</span>
  </button>

  {#if sources.length === 0}
    <div class="rounded-lg border border-dashed border-slate-300 bg-white p-3 text-xs text-slate-500">
      Click <strong>Folder</strong> to connect a local project directory and start live indexing.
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
              onclick={() => onSelectSource(source.id)}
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
                onclick={() => onSyncSource(source.id)}
                class="rounded p-1 text-slate-400 hover:bg-slate-200 hover:text-slate-700"
                title="Re-scan folder"
              >
                <RefreshCw class="h-3 w-3" />
              </button>
              <button
                type="button"
                onclick={() => onRemoveSource(source.id)}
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
            onSelect={onSelectFolder}
          />
        </li>
      {/each}
    </ul>
  {/if}
</aside>
