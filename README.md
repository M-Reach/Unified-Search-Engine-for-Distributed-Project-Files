# Unified Search Engine for Distributed Project Files

A cross-platform desktop & mobile-ready application (**Tauri 2.0 + Rust + Svelte 5**) that creates a unified, searchable full-text & semantic index across distributed AEC-O project file sources (**Local Filesystem**, **Box Cloud**, **Google Drive**, **OneDrive**, **Email IMAP**, and **NAS/SFTP**), inspired by SpaceDrive's Virtual Distributed Filesystem.

---

## Key Features

- **Multi-Source Connectors (Trait-based Plugin System):**
  - **Local Filesystem (`local_fs`):** Recursive directory scanning (`walkdir`), MIME & metadata extraction, and live debounced file watching (`notify`).
  - **Box Cloud (`box_api`):** OAuth 2.0 browser flow with local loopback callback (`http://127.0.0.1:42813/callback`), quick Developer Token mode, paginated folder sync, on-demand file download for extraction, and periodic Box Events API delta polling.
  - **Google Drive (`google_drive` — v0.2.0):** OAuth 2.0 loopback (`http://127.0.0.1:42814/callback`), Drive API v3 recursive scan, Google Docs/Sheets/Slides export to text/CSV, and Changes API delta sync.
  - **OneDrive (`onedrive` — v0.2.0):** Microsoft Graph OAuth 2.0 loopback (`http://127.0.0.1:42815/callback`), Graph Delta API recursive & incremental sync, and on-demand file download.
  - **Email IMAP (`imap_mail` — Bonus):** TLS IMAP login, MIME parsing (`mail-parser`), indexing both email bodies (`.eml`) and PDF/Word/Excel attachments.
  - **NAS / SFTP (`sftp` — Bonus):** Pure-Rust async SSH/SFTP (`russh` + `russh-sftp`) recursive scanning and on-demand file download (auto-skipping Synology `@eaDir` / `#recycle`).
- **OS Keyring Credential Security (v0.2.0):**
  - All OAuth tokens and IMAP/SFTP credentials are stored in the native OS Keyring (**Windows Credential Manager**, **macOS Keychain**, or **Linux Secret Service** via `keyring`) rather than plaintext in SQLite, with automatic migration of legacy entries.
- **iOS / Mobile Companion App (v0.3.0 & v0.4.0):**
  - **LAN Companion PWA (v0.3.0):** Toggleable local Wi-Fi server (`axum` on port `42820`, off by default) secured with a per-session random pairing token and scannable **QR code** (`Add to Home Screen` in iOS Safari).
  - **Native Tauri 2 iOS Target + Cloud Build (v0.4.0):** Desktop-only crates (`extractous`, `notify`) are gated via `#[cfg(not(any(target_os = "android", target_os = "ios")))]` with a pure-Rust text fallback and native Apple Keychain (`keyring` `apple-native`). Includes a GitHub Actions `macos-latest` workflow (`.github/workflows/ios-build.yml`) that runs `tauri ios init` and builds the native Xcode iOS app automatically.
- **Document Text Extraction (`extractous`):**
  - Extracts text and metadata from PDFs, Word (`.doc`/`.docx`), Excel (`.xls`/`.xlsx`), PowerPoint, Markdown, CSV, JSON, XML, `.ids`, `.ifc`, and source files on a non-blocking background worker pool.
  - Skips binary media/archives cleanly while still keeping them searchable by filename.
- **Full-Text, Fuzzy & Semantic Vector Search (`tantivy` + 384-dim embeddings):**
  - BM25 relevance ranking with boosted filename (3x) and path (1.5x) fields, typo-tolerant **fuzzy matching**, highlighted match snippets, and faceted filtering by **source**, **file type**, and **modified date**.
  - **Semantic & Hybrid Search (Bonus):** Local 384-dimensional subword & bigram vector embeddings stored in SQLite (`document_embeddings`) with Cosine Similarity and **Reciprocal Rank Fusion (RRF)** combining Tantivy BM25 + vector similarity.
- **Hybrid Explorer + Search-First UI (`Svelte 5 + Tailwind CSS`):**
  - 3-pane layout: recursive expandable folder tree sidebar, ranked results/explorer list, and metadata + extracted text preview pane with **Open / Open in Box**, **Copy Path**, and **Show in Explorer** actions.
  - Keyboard shortcuts: `Ctrl+K` (focus search), `↑`/`↓` (navigate documents), `Esc` (clear search / close modal).

---

## System Architecture

```mermaid
flowchart TB
    UI["Desktop UI (Tauri 2.0 + Svelte 5 + Tailwind)"]
    PWA["LAN Companion PWA (Axum + QR Pairing)"]
    IPC["Tauri Host: Commands, State & Workers (src-tauri)"]
    Core["crates/core (Models + Connector Trait)"]
    Conn["crates/connectors (LocalFs, Box, GDrive, OneDrive, IMAP, SFTP)"]
    Ext["crates/extractor (Extractous + Mobile Fallback)"]
    Search["crates/search (Tantivy BM25 + Fuzzy + Semantic Vectors)"]
    DB["crates/storage (SQLite WAL + OS Keyring Vault)"]

    UI <--> IPC
    PWA <--> Search
    PWA <--> DB
    IPC --> Conn
    IPC --> Ext
    IPC --> Search
    IPC --> DB
    Conn -.-> Core
    Ext --> Search
    Ext --> DB
```

### Workspace Layout

| Path | Role |
| --- | --- |
| `src/` | Svelte 5 + TypeScript + Tailwind CSS frontend (`App.svelte`, `lib/api.ts`, `lib/format.ts`, `lib/components/`, `lib/components/modals/`) |
| `src-tauri/` | Tauri 2.0 host split into `state.rs`, `workers.rs`, `companion.rs`, `commands/` (`sources`, `search`, `companion`), and E2E test (`tests/e2e_pipeline.rs`) |
| `crates/core/` | Shared domain models (`SourceInfo`, `FolderRecord`, `DocumentRecord`, `SearchQuery`, `SearchHit`) and the `Connector` trait |
| `crates/storage/` | Embedded SQLite (`sqlx`, WAL mode) split into `schema.rs`, `sources.rs`, `sync.rs`, `documents.rs`, `embeddings.rs`, and OS Keyring (`keyring_store.rs`) |
| `crates/connectors/` | Source connectors: `local_fs`, `box_api`, `google_drive`, `onedrive`, `imap_mail`, and `sftp` |
| `crates/extractor/` | `ExtractousExtractor` wrapper for PDF/Office/text extraction (with pure-Rust mobile fallback) and preview generation |
| `crates/search/` | `TantivySearchEngine` (BM25 + fuzzy + facets + snippets) and `semantic.rs` (384-dim embeddings + Reciprocal Rank Fusion) |
| `docs/` | Course & project specification documents |

---

## Getting Started

### Prerequisites
- **Rust** (stable toolchain; on Windows, MSVC Build Tools + Windows 10/11 SDK)
- **Node.js** (v20+) & **pnpm**
- **WebView2** (preinstalled on Windows 10/11; WebKitGTK on Linux; WebKit on macOS)

### Run in Development
```bash
pnpm install
pnpm tauri dev
```

### Build Production Bundle
```bash
pnpm tauri build
```

### Run Tests & Type Checks
```bash
# Rust unit + end-to-end pipeline integration tests
cargo test --workspace

# Svelte / TypeScript diagnostics & production frontend bundle
pnpm check
pnpm build
```

---

## Connecting Box Cloud

Click **+ Box** in the Sources sidebar and choose either method:

1. **OAuth 2.0 (Recommended):**
   - Create a **Custom App** (User Authentication / OAuth 2.0) in the [Box Developer Console](https://app.box.com/developers/console).
   - Under **Configuration → OAuth 2.0 Redirect URI**, add:
     ```
     http://127.0.0.1:42813/callback
     ```
   - Copy your **Client ID** and **Client Secret** into the **Connect Box Cloud** modal and click **Sign in with Box**.
   - Approve access in your browser—tokens are stored locally and refreshed automatically.
2. **Developer Token (Quick Test):**
   - In Box Developer Console → **Configuration → Developer Token**, click **Generate Developer Token** (valid for 60 minutes) and paste it into the **Developer Token** tab.

---

## Course Context
Built for **Software Lab 2026**, Chair of Computing in Civil and Building Engineering (CCBE), Technical University of Munich (TUM).
