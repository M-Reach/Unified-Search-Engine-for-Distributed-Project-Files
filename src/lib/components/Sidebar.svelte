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

<aside class="flex flex-col border-r border-slate-200 bg-slate-50/80 p-3 overflow-y-auto dark:border-slate-800 dark:bg-slate-900/60">
  <div class="mb-2 flex items-center justify-between px-1">
    <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400 dark:text-slate-500">
      Connect Source
    </span>
  </div>

  <div class="mb-4 grid grid-cols-2 gap-1.5">
    <button
      type="button"
      onclick={onAddLocalFolder}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1.5 rounded-lg bg-indigo-600 px-2 py-1.5 text-[11px] font-medium text-white shadow-2xs transition hover:bg-indigo-700 disabled:opacity-50 dark:bg-indigo-500 dark:hover:bg-indigo-600"
      title="Add local folder"
    >
      <FolderPlus class="h-3.5 w-3.5" />
      Folder
    </button>
    <button
      type="button"
      onclick={() => onOpenCloudModal("box")}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-[11px] font-medium text-slate-700 shadow-2xs transition hover:border-slate-300 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700/80 dark:bg-slate-800/80 dark:text-slate-200 dark:hover:border-slate-600 dark:hover:bg-slate-800"
      title="Connect Box Cloud"
    >
      <Cloud class="h-3.5 w-3.5 text-blue-500" />
      Box
    </button>
    <button
      type="button"
      onclick={onOpenImapModal}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-[11px] font-medium text-slate-700 shadow-2xs transition hover:border-slate-300 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700/80 dark:bg-slate-800/80 dark:text-slate-200 dark:hover:border-slate-600 dark:hover:bg-slate-800"
      title="Connect Email (IMAP)"
    >
      <Mail class="h-3.5 w-3.5 text-violet-500" />
      Email
    </button>
    <button
      type="button"
      onclick={onOpenSftpModal}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-[11px] font-medium text-slate-700 shadow-2xs transition hover:border-slate-300 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700/80 dark:bg-slate-800/80 dark:text-slate-200 dark:hover:border-slate-600 dark:hover:bg-slate-800"
      title="Connect NAS / SFTP"
    >
      <Server class="h-3.5 w-3.5 text-teal-500" />
      NAS / SFTP
    </button>
    <button
      type="button"
      onclick={() => onOpenCloudModal("gdrive")}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-[11px] font-medium text-slate-700 shadow-2xs transition hover:border-slate-300 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700/80 dark:bg-slate-800/80 dark:text-slate-200 dark:hover:border-slate-600 dark:hover:bg-slate-800"
      title="Connect Google Drive"
    >
      <Cloud class="h-3.5 w-3.5 text-emerald-500" />
      GDrive
    </button>
    <button
      type="button"
      onclick={() => onOpenCloudModal("onedrive")}
      disabled={loading}
      class="inline-flex items-center justify-center gap-1.5 rounded-lg border border-slate-200 bg-white px-2 py-1.5 text-[11px] font-medium text-slate-700 shadow-2xs transition hover:border-slate-300 hover:bg-slate-50 disabled:opacity-50 dark:border-slate-700/80 dark:bg-slate-800/80 dark:text-slate-200 dark:hover:border-slate-600 dark:hover:bg-slate-800"
      title="Connect OneDrive"
    >
      <Cloud class="h-3.5 w-3.5 text-sky-500" />
      OneDrive
    </button>
  </div>

  <div class="mb-1.5 px-1">
    <span class="text-[11px] font-semibold uppercase tracking-wider text-slate-400 dark:text-slate-500">
      Library
    </span>
  </div>

  <button
    type="button"
    onclick={onSelectAllSources}
    class="mb-2 flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium transition {selectedSourceId === null
      ? 'bg-indigo-50 text-indigo-700 dark:bg-indigo-950/70 dark:text-indigo-300'
      : 'text-slate-700 hover:bg-slate-200/60 dark:text-slate-300 dark:hover:bg-slate-800/80'}"
  >
    <Layers class="h-3.5 w-3.5 shrink-0" />
    <span class="truncate">All Sources</span>
  </button>

  {#if sources.length === 0}
    <div class="rounded-lg border border-dashed border-slate-300 bg-white p-3 text-xs text-slate-500 dark:border-slate-700 dark:bg-slate-900/70 dark:text-slate-400">
      Click <strong class="text-slate-700 dark:text-slate-200">Folder</strong> to connect a local project directory and start live indexing.
    </div>
  {:else}
    <ul class="space-y-1.5">
      {#each sources as source}
        <li>
          <div
            class="group flex items-center justify-between rounded-lg px-2.5 py-1.5 text-xs transition {selectedSourceId === source.id && selectedFolderId === null
              ? 'bg-indigo-50 font-medium text-indigo-700 dark:bg-indigo-950/70 dark:text-indigo-300'
              : 'text-slate-700 hover:bg-slate-200/60 dark:text-slate-300 dark:hover:bg-slate-800/80'}"
          >
            <button
              type="button"
              onclick={() => onSelectSource(source.id)}
              class="flex min-w-0 flex-1 items-center gap-2 text-left"
            >
              {#if source.kind === "local_fs"}
                <Folder class="h-3.5 w-3.5 text-amber-500 shrink-0" />
              {:else if source.kind === "imap"}
                <Mail class="h-3.5 w-3.5 text-violet-500 shrink-0" />
              {:else if source.kind === "sftp"}
                <Server class="h-3.5 w-3.5 text-teal-500 shrink-0" />
              {:else if source.kind === "google_drive"}
                <Cloud class="h-3.5 w-3.5 text-emerald-500 shrink-0" />
              {:else if source.kind === "onedrive"}
                <Cloud class="h-3.5 w-3.5 text-sky-500 shrink-0" />
              {:else}
                <Cloud class="h-3.5 w-3.5 text-blue-500 shrink-0" />
              {/if}
              <span class="truncate" title={source.root_path}>{source.name}</span>
            </button>
            <div class="flex items-center gap-0.5 opacity-0 transition group-hover:opacity-100">
              <button
                type="button"
                onclick={() => onSyncSource(source.id)}
                class="rounded p-1 text-slate-400 hover:bg-slate-200 hover:text-slate-700 dark:hover:bg-slate-700 dark:hover:text-slate-200"
                title="Re-scan source"
              >
                <RefreshCw class="h-3 w-3" />
              </button>
              <button
                type="button"
                onclick={() => onRemoveSource(source.id)}
                class="rounded p-1 text-slate-400 hover:bg-red-100 hover:text-red-600 dark:hover:bg-red-950 dark:hover:text-red-400"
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
