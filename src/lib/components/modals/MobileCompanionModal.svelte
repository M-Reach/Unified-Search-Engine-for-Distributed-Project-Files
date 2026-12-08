<script lang="ts">
  import { Smartphone, X } from "lucide-svelte";
  import type { CompanionStatus } from "../../types";

  interface Props {
    status: CompanionStatus;
    busy: boolean;
    onToggle: () => void;
    onClose: () => void;
  }

  let { status, busy, onToggle, onClose }: Props = $props();
</script>

<div class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-4">
  <div class="w-full max-w-md rounded-xl border border-slate-200 bg-white p-5 shadow-xl">
    <div class="mb-3 flex items-center justify-between">
      <div class="flex items-center gap-2">
        <Smartphone class="h-5 w-5 text-blue-600" />
        <h2 class="text-base font-semibold text-slate-900">iOS / Mobile Companion</h2>
      </div>
      <button
        type="button"
        onclick={onClose}
        class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600"
      >
        <X class="h-4 w-4" />
      </button>
    </div>

    <p class="mb-4 text-xs text-slate-600 leading-relaxed">
      Start the local Wi-Fi companion server to search your entire desktop &amp; cloud index from your iPhone or iPad. Protected by a random per-session token.
    </p>

    {#if status.running && status.url}
      <div class="flex flex-col items-center gap-3 rounded-lg border border-slate-200 bg-slate-50 p-4">
        {#if status.qr_svg}
          <div class="rounded-lg bg-white p-2 shadow-xs">
            {@html status.qr_svg}
          </div>
        {/if}
        <code class="w-full break-all rounded bg-white px-2.5 py-1.5 text-center font-mono text-[11px] text-slate-700 border border-slate-200">
          {status.url}
        </code>
        <p class="text-center text-[11px] text-slate-500">
          1. Scan QR with iPhone Camera (same Wi-Fi).<br />
          2. In Safari, tap <strong>Share &rarr; Add to Home Screen</strong> for a full-screen iOS app.
        </p>
      </div>
    {:else}
      <div class="rounded-lg border border-dashed border-slate-300 bg-slate-50 p-4 text-center text-xs text-slate-500">
        Companion server is currently <strong>stopped</strong>.
      </div>
    {/if}

    <div class="mt-5 flex justify-end gap-2">
      <button
        type="button"
        onclick={onClose}
        class="rounded-lg border border-slate-200 px-3 py-1.5 text-xs font-medium text-slate-600 hover:bg-slate-50"
      >
        Close
      </button>
      <button
        type="button"
        onclick={onToggle}
        disabled={busy}
        class="inline-flex items-center gap-1.5 rounded-lg px-3.5 py-1.5 text-xs font-medium text-white disabled:opacity-50 {status.running
          ? 'bg-red-600 hover:bg-red-700'
          : 'bg-blue-600 hover:bg-blue-700'}"
      >
        {status.running ? "Stop Companion Server" : "Start Companion Server"}
      </button>
    </div>
  </div>
</div>
