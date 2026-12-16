# Unified Search Engine for Distributed Project Files

A cross-platform desktop and mobile-ready app (**Tauri 2.0 + Rust + Svelte 5**) that builds a unified full-text and semantic search index across local and cloud project file sources.

## Features

- **Multi-Source Connectors**
  - **Local Filesystem** (`local_fs`): Recursive scan and live debounced file watching (`notify`).
  - **Box Cloud** (`box_api`): OAuth 2.0 or Developer Token, recursive sync, and Events API delta polling.
  - **Google Drive** (`google_drive`): OAuth 2.0, Drive API v3 scan, Docs/Sheets/Slides export, and Changes API delta sync.
  - **OneDrive** (`onedrive`): Microsoft Graph OAuth 2.0 and Delta API incremental sync.
  - **Email** (`imap_mail`): TLS IMAP sync indexing email bodies and PDF/Office attachments.
  - **NAS / SFTP** (`sftp`): Async SSH/SFTP recursive scan and on-demand extraction.
- **Full-Text, Fuzzy & Hybrid Search**: `tantivy` BM25 ranking with boosted filename/path fields, typo-tolerant fuzzy matching, highlighted snippets, faceted filters (source, file type, date), and 384-dim semantic vector search combined via Reciprocal Rank Fusion (RRF).
- **Document Extraction**: Background extraction (`extractous`) for PDF, Word, Excel, PowerPoint, Markdown, CSV, JSON, XML, `.ids`, `.ifc`, and source files.
- **Credential Security**: OAuth tokens and IMAP/SFTP credentials are stored in the native OS Keyring (Windows Credential Manager, macOS Keychain, Linux Secret Service).
- **Mobile Companion**: Toggleable local Wi-Fi PWA (`axum` on port `42820`) with QR code pairing, plus a native Tauri 2 iOS target.
- **3-Pane Explorer UI**: Expandable folder tree, ranked results list, metadata & text preview pane, and keyboard shortcuts (`Ctrl+K`, `↑`/`↓`, `Esc`).

## Architecture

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

| Path | Role |
| --- | --- |
| `src/` | Svelte 5 + TypeScript + Tailwind CSS frontend (`App.svelte`, `lib/api.ts`, `lib/components/`) |
| `src-tauri/` | Tauri 2.0 host (`state.rs`, `workers.rs`, `companion.rs`, `commands/`, E2E tests) |
| `crates/core/` | Shared domain models and the `Connector` trait |
| `crates/storage/` | SQLite (`sqlx` WAL) metadata, sync state, embeddings, and OS Keyring store |
| `crates/connectors/` | Source connectors (`local_fs`, `box_api`, `google_drive`, `onedrive`, `imap_mail`, `sftp`) |
| `crates/extractor/` | Document text extraction (`extractous`) and pure-Rust mobile fallback |
| `crates/search/` | Tantivy full-text/fuzzy search and 384-dim semantic vector ranking |

## Getting Started

### Prerequisites

- **Rust** (stable toolchain; on Windows, MSVC Build Tools + Windows 10/11 SDK)
- **Node.js** (v20+) & **pnpm**
- **WebView2** (Windows), **WebKitGTK** (Linux), or **WebKit** (macOS)

### Commands

```bash
# Install frontend dependencies & run in development
pnpm install
pnpm tauri dev

# Build production bundle
pnpm tauri build

# Run Rust tests, Svelte/TS checks, and frontend build
cargo test --workspace
pnpm check
pnpm build
```

## OAuth Redirect URIs

When connecting cloud sources via OAuth 2.0, configure the matching loopback redirect URI in your provider's app console:

- **Box**: `http://127.0.0.1:42813/callback`
- **Google Drive**: `http://127.0.0.1:42814/callback`
- **OneDrive**: `http://127.0.0.1:42815/callback`

## License

Licensed under the [MIT License](LICENSE).
