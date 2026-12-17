<script lang="ts">
  import { Mail, RefreshCw, X } from "lucide-svelte";
  import { api } from "../../api";
  import type { SourceInfo } from "../../types";

  interface Props {
    onConnected: (source: SourceInfo) => void;
    onError: (msg: string) => void;
    onClose: () => void;
  }

  let { onConnected, onError, onClose }: Props = $props();

  let host = $state("imap.gmail.com");
  let port = $state(993);
  let username = $state("");
  let password = $state("");
  let mailbox = $state("INBOX");
  let maxMessages = $state(100);
  let sourceName = $state("");
  let connecting = $state(false);

  async function handleConnect() {
    if (!host.trim() || !username.trim() || !password) {
      onError("Please enter IMAP host, username, and password.");
      return;
    }
    connecting = true;
    try {
      const created = await api.connectImapSource({
        host: host.trim(),
        port: Number(port) || 993,
        username: username.trim(),
        password,
        mailbox: mailbox.trim() || "INBOX",
        maxMessages: Number(maxMessages) || 100,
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
        <Mail class="h-5 w-5 text-violet-600 dark:text-violet-400" />
        <h2 class="text-base font-semibold text-slate-900 dark:text-slate-100">Connect Email (IMAP)</h2>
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
        <label for="imap-name" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Display Name (optional)</label>
        <input
          id="imap-name"
          type="text"
          bind:value={sourceName}
          placeholder="e.g. Project Inbox"
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>
      <div class="grid grid-cols-[1fr_90px] gap-2">
        <div>
          <label for="imap-host" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">IMAP Host</label>
          <input
            id="imap-host"
            type="text"
            bind:value={host}
            placeholder="imap.gmail.com"
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
        <div>
          <label for="imap-port" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Port</label>
          <input
            id="imap-port"
            type="number"
            bind:value={port}
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
      </div>
      <div>
        <label for="imap-user" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Email / Username</label>
        <input
          id="imap-user"
          type="email"
          bind:value={username}
          placeholder="you@example.com"
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>
      <div>
        <label for="imap-pass" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Password / App Password</label>
        <input
          id="imap-pass"
          type="password"
          bind:value={password}
          placeholder="App-specific IMAP password"
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>
      <div class="grid grid-cols-2 gap-2">
        <div>
          <label for="imap-mbox" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Mailbox</label>
          <input
            id="imap-mbox"
            type="text"
            bind:value={mailbox}
            placeholder="INBOX"
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
        <div>
          <label for="imap-max" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Max Recent Emails</label>
          <input
            id="imap-max"
            type="number"
            min="1"
            max="500"
            bind:value={maxMessages}
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
      </div>
      <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500 dark:bg-slate-950/60 dark:text-slate-400">
        Indexes both email bodies and PDF/Word/Excel attachments via TLS. For Gmail or Outlook, use an App Password.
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
          Connect Mailbox
        {/if}
      </button>
    </div>
  </div>
</div>
