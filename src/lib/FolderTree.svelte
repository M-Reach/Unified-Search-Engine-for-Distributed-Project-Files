<script lang="ts">
  import { ChevronRight, ChevronDown, Folder } from "lucide-svelte";
  import type { FolderRecord } from "./types";
  import FolderTree from "./FolderTree.svelte";

  interface Props {
    sourceId: string;
    parentId: string | null;
    allFolders: FolderRecord[];
    selectedFolderId: string | null;
    onSelect: (sourceId: string, folderId: string) => void;
    depth?: number;
  }

  let {
    sourceId,
    parentId,
    allFolders,
    selectedFolderId,
    onSelect,
    depth = 0,
  }: Props = $props();

  let expanded = $state<Record<string, boolean>>({});

  let children = $derived(
    allFolders.filter((f) => f.source_id === sourceId && f.parent_id === parentId)
  );

  function hasChildren(folderId: string): boolean {
    return allFolders.some((f) => f.source_id === sourceId && f.parent_id === folderId);
  }

  function toggleExpand(folderId: string, e: MouseEvent) {
    e.stopPropagation();
    expanded[folderId] = !expanded[folderId];
  }
</script>

{#if children.length > 0}
  <ul class="mt-0.5 space-y-0.5 {depth > 0 ? 'ml-3 border-l border-slate-200 pl-2 dark:border-slate-800' : 'ml-3 border-l border-slate-200 pl-1.5 dark:border-slate-800'}">
    {#each children as folder (folder.id)}
      {@const hasKids = hasChildren(folder.id)}
      {@const isOpen = !!expanded[folder.id]}
      <li>
        <div
          class="flex items-center gap-1 rounded-md px-1.5 py-1 text-xs transition {selectedFolderId === folder.id
            ? 'bg-indigo-50 font-medium text-indigo-700 dark:bg-indigo-950/70 dark:text-indigo-300'
            : 'text-slate-600 hover:bg-slate-200/60 dark:text-slate-400 dark:hover:bg-slate-800/80'}"
        >
          {#if hasKids}
            <button
              type="button"
              onclick={(e) => toggleExpand(folder.id, e)}
              class="rounded p-0.5 text-slate-400 hover:bg-slate-200 hover:text-slate-700 dark:hover:bg-slate-700 dark:hover:text-slate-200"
              aria-label={isOpen ? "Collapse folder" : "Expand folder"}
            >
              {#if isOpen}
                <ChevronDown class="h-3 w-3" />
              {:else}
                <ChevronRight class="h-3 w-3" />
              {/if}
            </button>
          {:else}
            <span class="w-4 shrink-0"></span>
          {/if}

          <button
            type="button"
            onclick={() => onSelect(sourceId, folder.id)}
            class="flex min-w-0 flex-1 items-center gap-1.5 text-left"
          >
            <Folder class="h-3.5 w-3.5 text-slate-400 dark:text-slate-500 shrink-0" />
            <span class="truncate" title={folder.path}>{folder.name}</span>
          </button>
        </div>

        {#if hasKids && isOpen}
          <FolderTree
            {sourceId}
            parentId={folder.id}
            {allFolders}
            {selectedFolderId}
            {onSelect}
            depth={depth + 1}
          />
        {/if}
      </li>
    {/each}
  </ul>
{/if}
