<script lang="ts">
  import { Cloud, RefreshCw, X } from "lucide-svelte";
  import { api } from "../../api";
  import type { SourceInfo } from "../../types";

  export type CloudProvider = "box" | "gdrive" | "onedrive";

  interface Props {
    provider: CloudProvider;
    onConnected: (source: SourceInfo) => void;
    onError: (msg: string) => void;
    onClose: () => void;
  }

  let { provider, onConnected, onError, onClose }: Props = $props();

  let authTab = $state<"oauth" | "token">("oauth");
  let clientId = $state("");
  let clientSecret = $state("");
  let accessToken = $state("");
  let sourceName = $state("");
  let connecting = $state(false);

  const meta = $derived.by(() => {
    switch (provider) {
      case "box":
        return {
          title: "Connect Box Cloud",
          iconColor: "text-blue-600",
          tokenTabLabel: "Developer Token",
          namePlaceholder: "e.g. Box Cloud",
          clientIdPlaceholder: "Box App Client ID",
          clientSecretPlaceholder: "Box App Client Secret",
          tokenLabel: "Developer Token",
          tokenPlaceholder: "Paste 60-minute Box Developer Token",
          redirectUri: "http://127.0.0.1:42813/callback",
          oauthHint:
            "Add http://127.0.0.1:42813/callback as a Redirect URI in your Box Developer Console app.",
          tokenHint:
            "Generate a quick test token in Box Developer Console → Configuration → Developer Token.",
          signInLabel: "Sign in with Box",
        };
      case "gdrive":
        return {
          title: "Connect Google Drive",
          iconColor: "text-emerald-600",
          tokenTabLabel: "Access Token",
          namePlaceholder: "e.g. Project Google Drive",
          clientIdPlaceholder: "Google Cloud OAuth Client ID",
          clientSecretPlaceholder: "OAuth Client Secret",
          tokenLabel: "OAuth Access Token",
          tokenPlaceholder: "Paste OAuth2 Bearer Access Token",
          redirectUri: "http://127.0.0.1:42814/callback",
          oauthHint:
            "Redirect URI: http://127.0.0.1:42814/callback. Tokens are stored securely in your OS Keyring.",
          tokenHint: null,
          signInLabel: "Sign in with Google",
        };
      case "onedrive":
        return {
          title: "Connect OneDrive",
          iconColor: "text-sky-600",
          tokenTabLabel: "Access Token",
          namePlaceholder: "e.g. Work OneDrive",
          clientIdPlaceholder: "Azure App Client ID",
          clientSecretPlaceholder: "OAuth Client Secret",
          tokenLabel: "OAuth Access Token",
          tokenPlaceholder: "Paste OAuth2 Bearer Access Token",
          redirectUri: "http://127.0.0.1:42815/callback",
          oauthHint:
            "Redirect URI: http://127.0.0.1:42815/callback. Tokens are stored securely in your OS Keyring.",
          tokenHint: null,
          signInLabel: "Sign in with Microsoft",
        };
    }
  });

  async function handleSubmit() {
    const trimmedName = sourceName.trim() || null;

    if (authTab === "oauth") {
      if (!clientId.trim() || !clientSecret.trim()) {
        onError("Please enter both Client ID and Client Secret.");
        return;
      }
    } else if (!accessToken.trim()) {
      onError(
        provider === "box"
          ? "Please enter a Box Developer Token."
          : "Please enter an OAuth Access Token."
      );
      return;
    }

    connecting = true;
    try {
      let created: SourceInfo;
      if (authTab === "oauth") {
        const params = {
          clientId: clientId.trim(),
          clientSecret: clientSecret.trim(),
          sourceName: trimmedName,
        };
        created =
          provider === "box"
            ? await api.connectBoxOAuth(params)
            : provider === "gdrive"
              ? await api.connectGdriveOAuth(params)
              : await api.connectOnedriveOAuth(params);
      } else {
        const params = {
          accessToken: accessToken.trim(),
          sourceName: trimmedName,
        };
        created =
          provider === "box"
            ? await api.connectBoxToken(params)
            : provider === "gdrive"
              ? await api.connectGdriveToken(params)
              : await api.connectOnedriveToken(params);
      }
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
        <Cloud class="h-5 w-5 {meta.iconColor}" />
        <h2 class="text-base font-semibold text-slate-900 dark:text-slate-100">{meta.title}</h2>
      </div>
      <button
        type="button"
        onclick={onClose}
        class="rounded p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-slate-800 dark:hover:text-slate-200"
      >
        <X class="h-4 w-4" />
      </button>
    </div>

    <div class="mb-4 flex rounded-lg bg-slate-100 p-1 text-xs font-medium dark:bg-slate-800">
      <button
        type="button"
        onclick={() => (authTab = "oauth")}
        class="flex-1 rounded-md py-1.5 transition {authTab === 'oauth'
          ? 'bg-white text-slate-900 shadow-xs dark:bg-slate-700 dark:text-slate-100'
          : 'text-slate-500 hover:text-slate-700 dark:text-slate-400 dark:hover:text-slate-200'}"
      >
        OAuth 2.0 (Browser)
      </button>
      <button
        type="button"
        onclick={() => (authTab = "token")}
        class="flex-1 rounded-md py-1.5 transition {authTab === 'token'
          ? 'bg-white text-slate-900 shadow-xs dark:bg-slate-700 dark:text-slate-100'
          : 'text-slate-500 hover:text-slate-700 dark:text-slate-400 dark:hover:text-slate-200'}"
      >
        {meta.tokenTabLabel}
      </button>
    </div>

    <div class="space-y-3 text-xs">
      <div>
        <label for="cloud-name" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Display Name (optional)</label>
        <input
          id="cloud-name"
          type="text"
          bind:value={sourceName}
          placeholder={meta.namePlaceholder}
          class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
        />
      </div>

      {#if authTab === "oauth"}
        <div>
          <label for="cloud-cid" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Client ID</label>
          <input
            id="cloud-cid"
            type="text"
            bind:value={clientId}
            placeholder={meta.clientIdPlaceholder}
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
        <div>
          <label for="cloud-secret" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">Client Secret</label>
          <input
            id="cloud-secret"
            type="password"
            bind:value={clientSecret}
            placeholder={meta.clientSecretPlaceholder}
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
        <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500 dark:bg-slate-950/60 dark:text-slate-400">
          {meta.oauthHint}
        </p>
      {:else}
        <div>
          <label for="cloud-tok" class="mb-1 block font-medium text-slate-700 dark:text-slate-300">{meta.tokenLabel}</label>
          <input
            id="cloud-tok"
            type="password"
            bind:value={accessToken}
            placeholder={meta.tokenPlaceholder}
            class="w-full rounded-lg border border-slate-200 bg-white px-3 py-1.5 text-sm text-slate-900 outline-none focus:border-indigo-500 dark:border-slate-700 dark:bg-slate-800 dark:text-slate-100"
          />
        </div>
        {#if meta.tokenHint}
          <p class="rounded-md bg-slate-50 p-2 text-[11px] text-slate-500 dark:bg-slate-950/60 dark:text-slate-400">
            {meta.tokenHint}
          </p>
        {/if}
      {/if}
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
        onclick={handleSubmit}
        disabled={connecting}
        class="inline-flex items-center gap-1.5 rounded-lg bg-indigo-600 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-700 disabled:opacity-50"
      >
        {#if connecting}
          <RefreshCw class="h-3.5 w-3.5 animate-spin" />
          {authTab === "oauth" ? "Waiting for Browser..." : "Connecting..."}
        {:else}
          {authTab === "oauth" ? meta.signInLabel : "Connect"}
        {/if}
      </button>
    </div>
  </div>
</div>
