# Unified Search Engine for Distributed Project Files

[![CI (Tests & Type Checks)](https://github.com/M-Reach/Unified-Search-Engine-for-Distributed-Project-Files/actions/workflows/ci.yml/badge.svg)](https://github.com/M-Reach/Unified-Search-Engine-for-Distributed-Project-Files/actions/workflows/ci.yml)

A cross-platform desktop and mobile-ready app (**Tauri 2.0 + Rust + Svelte 5**) that builds a unified full-text and semantic search index across local and cloud project files.

![Unified Search Engine UI](docs/screenshot.png)

## Features

- **Multi-Source Connectors**: Index **Local Folders** (with live file watching), **Box Cloud**, **Google Drive**, **OneDrive**, **Email (IMAP)** (bodies + attachments), and **NAS / SFTP**.
- **Hybrid, Fuzzy & Offline Semantic Search**: Combines BM25 full-text ranking, typo-tolerant fuzzy matching, highlighted snippets, faceted filters (source, file type, date), and **100% local** 384-dim semantic vector search (no external API keys required) via Reciprocal Rank Fusion.
- **Background Document Extraction**: Extracts text from PDF, Word, Excel, PowerPoint, and text-based formats (Markdown, CSV, JSON, XML, `.ids`, `.ifc`, and source code).
- **OS Keyring Credential Security**: Stores OAuth tokens and IMAP/SFTP credentials in the native OS Keyring (Windows Credential Manager, macOS Keychain, Linux Secret Service).
- **Mobile Companion**: Toggleable local Wi-Fi PWA with QR code pairing, plus a native Tauri 2 iOS target.
- **3-Pane Explorer UI**: Expandable folder tree, ranked results list, metadata & text preview pane, and keyboard shortcuts (`Ctrl+K`, `↑`/`↓`, `Esc`).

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

# Run Rust tests, frontend tests, type checks, and production build
cargo test --workspace
pnpm test
pnpm check
pnpm build
```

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
    IPC --> PWA
    PWA <--> Search
    PWA <--> DB
    IPC --> Conn
    IPC --> Ext
    IPC --> Search
    IPC --> DB
    Conn -.-> Core
    Ext -.-> Core
    Search -.-> Core
    DB -.-> Core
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

## OAuth Redirect URIs

When connecting cloud sources via OAuth 2.0, configure the matching loopback redirect URI in your provider's app console:

- **Box**: `http://127.0.0.1:42813/callback`
- **Google Drive**: `http://127.0.0.1:42814/callback`
- **OneDrive**: `http://127.0.0.1:42815/callback`

## License

This project is open-source software distributed under the [MIT License](LICENSE). See the license file for full terms and copyright details.
