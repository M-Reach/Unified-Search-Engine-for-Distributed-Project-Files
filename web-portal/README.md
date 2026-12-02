# Unified Search Engine — Next.js Web & Team Portal

An additive Next.js App Router web portal (`web-portal/`) that sits alongside the existing **Tauri 2.0 + Rust + Svelte 5** desktop app without replacing any existing features.

## What It Adds
- **Server-Side BFF Proxy (`/api/*`):** Keeps the Tauri LAN Companion pairing token in an `HttpOnly` cookie (or `COMPANION_URL` / `COMPANION_TOKEN` server env vars) instead of exposing it in browser URLs or client JavaScript.
- **SSR + Shareable URLs:** Search queries, modes (`hybrid` / `keyword` / `semantic`), fuzzy toggle, source filters, and file-type facets sync to the URL (`/?q=fire&mode=hybrid&ext=ids`) and render on the server.
- **Deep-Linkable Document Pages:** `/documents/[id]` provides a shareable metadata & extracted-text preview page.
- **Built-in Demo Sandbox Mode:** Works out of the box with sample AEC-O files (`.ifc`, `.ids`, `.pdf`, `.xlsx`, `.docx`, `.eml`, `.md`) and switches seamlessly to your live Rust Companion server (`http://127.0.0.1:42820` or LAN IP).

## Quick Start

```powershell
cd web-portal
pnpm install --ignore-workspace
pnpm dev
```

Open `http://localhost:3000`.

## Connecting to the Live Desktop App
1. Start the desktop app (`pnpm tauri dev` in the repo root) and enable the **LAN Companion Server** (port `42820`).
2. In the Web Portal header, click **Demo Sandbox Mode** → paste either:
   - the full QR URL (`http://192.168.x.x:42820/?token=...`), or
   - the base URL (`http://127.0.0.1:42820`) and pairing token separately.
3. Alternatively, create `web-portal/.env.local`:
   ```env
   COMPANION_URL=http://127.0.0.1:42820
   COMPANION_TOKEN=your-pairing-token
   ```
