<script lang="ts">
  import { Server, RefreshCw, X } from "lucide-svelte";
  import { api } from "../../api";
  import type { SourceInfo } from "../../types";

  interface Props {
    onConnected: (source: SourceInfo) => void;
    onError: (msg: string) => void;
    onClose: () => void;
  }

  let { onConnected, onError, onClose }: Props = $props();

  let host = $state("");
  let port = $state(22);
  let username = $state("");
  let password = $state("");
  let remotePath = $state("/projects");
  let sourceName = $state("");
  let connecting = $state(false);

  async function handleConnect() {
    if (!host.trim() || !username.trim() || !password) {
      onError("Please enter SFTP host, username, and password.");
      return;
    }
    connecting = true;
    try {
      const created = await api.connectSftpSource({
        host: host.trim(),
        port: Number(port) || 22,
        username: username.trim(),
        password,
        remotePath: remotePath.trim() || "/",
        sourceName: sourceName.trim() || null,
      });
      onConnected(created);
    } catch (err) {
      onError(String(err));
    } finally {
      connecting = false;
    }
  }
</script>

<div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/60 p-4 backdrop-blur-xs">
  <div class="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-xl dark:border-slate-800 dark:bg-slate-900">
    <div class="mb-3 flex items-center justify-between">
      <div class="flex items-center gap-2">
        <Server class="h-5 w-5 text-teal-600 dark:text-teal-400" />
        <h2 class="text-base font-semibold text-slate-900 dark:text-slate-100">Connect NAS / SFTP</h2>
      </div>
      <button
        type="button"
        onclick={onClose}
        class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-slate-800 dark:hover:text-slate-200"
      >
        <X class="h-4 w-4" />
      </button>
    </div>

    <div class="space-y-3 text-xs">
      <div>
        <label for="sftp-name" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Display Name (optional)</label>
        <input
          id="sftp-name"
          type="text"
          bind:value={sourceName}
          placeholder="e.g. Office NAS"
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>
      <div class="grid grid-cols-[1fr_90px] gap-2">
        <div>
          <label for="sftp-host" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Host / IP</label>
          <input
            id="sftp-host"
            type="text"
            bind:value={host}
            placeholder="192.168.1.50 or nas.local"
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
        <div>
          <label for="sftp-port" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Port</label>
          <input
            id="sftp-port"
            type="number"
            bind:value={port}
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
      </div>
      <div>
        <label for="sftp-user" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Username</label>
        <input
          id="sftp-user"
          type="text"
          bind:value={username}
          placeholder="sftp-user"
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>
      <div>
        <label for="sftp-pass" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Password</label>
        <input
          id="sftp-pass"
          type="password"
          bind:value={password}
          placeholder="SSH / SFTP password"
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>
      <div>
        <label for="sftp-path" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Remote Directory</label>
        <input
          id="sftp-path"
          type="text"
          bind:value={remotePath}
          placeholder="/projects"
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>
      <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500 dark:bg-slate-950/60 dark:text-slate-400">
        Recursively scans the remote SFTP directory (skipping Synology <code>@eaDir</code> and <code>#recycle</code>) and extracts document text on demand.
      </p>
    </div>

    <div class="mt-5 flex justify-end gap-2">
      <button
        type="button"
        onclick={onClose}
        disabled={connecting}
        class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50 dark:border-slate-700 dark:text-slate-300 dark:hover:bg-slate-800"
      >
        Cancel
      </button>
      <button
        type="button"
        onclick={handleConnect}
        disabled={connecting}
        class="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
      >
        {#if connecting}
          <RefreshCw class="h-3.5 w-3.5 animate-spin" />
          Connecting...
        {:else}
          Connect NAS / SFTP
        {/if}
      </button>
    </div>
  </div>
</div>
