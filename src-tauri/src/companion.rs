//! Optional LAN Companion HTTP Server & Mobile PWA UI for iOS / Android devices.
//!
//! Runs locally on the user's Wi-Fi (`0.0.0.0:42820`), protected by a per-session
//! random pairing token and scannable QR code.

use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Json};
use axum::routing::get;
use axum::Router;
use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tracing::info;
use unified_search_core::{
    DocumentRecord, SearchFilters, SearchHit, SearchMode, SearchQuery, SourceInfo, SourceKind,
    SystemStatus,
};
use unified_search_index::{
    cosine_similarity, decode_vector, reciprocal_rank_fusion, LocalSemanticEmbedder, RawSearchHit,
    TantivySearchEngine,
};
use unified_search_storage::MetadataStore;
use uuid::Uuid;

pub const COMPANION_PORT: u16 = 42820;

#[derive(Debug, Clone, Serialize)]
pub struct CompanionStatus {
    pub running: bool,
    pub url: Option<String>,
    pub token: Option<String>,
    pub qr_svg: Option<String>,
}

pub struct CompanionHandle {
    pub status: CompanionStatus,
    pub shutdown_tx: oneshot::Sender<()>,
}

#[derive(Clone)]
struct ServerState {
    store: MetadataStore,
    search_engine: Arc<TantivySearchEngine>,
    embedder: Arc<LocalSemanticEmbedder>,
    token: String,
    app_data_dir: String,
}

#[derive(Deserialize)]
struct AuthQuery {
    token: Option<String>,
}

#[derive(Deserialize)]
struct SearchParams {
    token: Option<String>,
    q: Option<String>,
    mode: Option<String>,
    fuzzy: Option<bool>,
    ext: Option<String>,
    kind: Option<String>,
    source_id: Option<String>,
}

#[derive(Deserialize)]
struct DocsParams {
    token: Option<String>,
    source_id: Option<String>,
    kind: Option<String>,
    ext: Option<String>,
}

fn detect_lan_ip() -> String {
    if let Ok(sock) = UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                return addr.ip().to_string();
            }
        }
    }
    "127.0.0.1".to_string()
}

fn render_qr_svg(content: &str) -> Option<String> {
    let code = QrCode::new(content.as_bytes()).ok()?;
    Some(
        code.render::<svg::Color>()
            .min_dimensions(200, 200)
            .dark_color(svg::Color("#0f172a"))
            .light_color(svg::Color("#ffffff"))
            .build(),
    )
}

fn check_auth(headers: &HeaderMap, query_token: Option<&str>, expected: &str) -> bool {
    if let Some(tok) = query_token {
        if tok == expected {
            return true;
        }
    }
    if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            if bearer.trim() == expected {
                return true;
            }
        }
    }
    false
}

fn parse_source_kind(val: Option<&str>) -> Option<SourceKind> {
    match val?.trim() {
        "" | "all" => None,
        other => Some(SourceKind::from_str_lossy(other)),
    }
}

fn build_router(state: ServerState) -> Router {
    Router::new()
        .route("/", get(serve_pwa_html))
        .route("/manifest.json", get(serve_manifest))
        .route("/api/status", get(api_status))
        .route("/api/sources", get(api_sources))
        .route("/api/documents", get(api_documents))
        .route("/api/search", get(api_search))
        .with_state(state)
}

pub async fn start_companion_server(
    store: MetadataStore,
    search_engine: Arc<TantivySearchEngine>,
    embedder: Arc<LocalSemanticEmbedder>,
    app_data_dir: String,
) -> Result<CompanionHandle, String> {
    let token = Uuid::new_v4().simple().to_string();
    let lan_ip = detect_lan_ip();
    let url = format!("http://{lan_ip}:{COMPANION_PORT}/?token={token}");
    let qr_svg = render_qr_svg(&url);

    let state = ServerState {
        store,
        search_engine,
        embedder,
        token: token.clone(),
        app_data_dir,
    };

    let addr = SocketAddr::from(([0, 0, 0, 0], COMPANION_PORT));
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|e| format!("Failed to bind companion port {COMPANION_PORT}: {e}"))?;

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let router = build_router(state);

    tokio::spawn(async move {
        let _ = axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            })
            .await;
    });

    info!("iOS/Mobile Companion server started at {}", url);

    Ok(CompanionHandle {
        status: CompanionStatus {
            running: true,
            url: Some(url),
            token: Some(token),
            qr_svg,
        },
        shutdown_tx,
    })
}

async fn serve_pwa_html() -> Html<&'static str> {
    Html(MOBILE_PWA_HTML)
}

async fn serve_manifest() -> impl IntoResponse {
    (
        [(axum::http::header::CONTENT_TYPE, "application/manifest+json")],
        MOBILE_MANIFEST_JSON,
    )
}

async fn api_status(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    if !check_auth(&headers, q.token.as_deref(), &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match state.store.counts().await {
        Ok((sources_count, documents_count, indexed_count)) => {
            let (pending_count, failed_count) = state
                .store
                .pending_and_failed_counts()
                .await
                .unwrap_or((0, 0));
            Json(SystemStatus {
                sources_count,
                documents_count,
                indexed_count,
                pending_count,
                failed_count,
                app_data_dir: state.app_data_dir.clone(),
            })
            .into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn api_sources(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(q): Query<AuthQuery>,
) -> impl IntoResponse {
    if !check_auth(&headers, q.token.as_deref(), &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match state.store.list_sources().await {
        Ok(sources) => Json::<Vec<SourceInfo>>(sources).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn api_documents(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(p): Query<DocsParams>,
) -> impl IntoResponse {
    if !check_auth(&headers, p.token.as_deref(), &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let kind = parse_source_kind(p.kind.as_deref());
    match state
        .store
        .list_documents(
            p.source_id.as_deref().filter(|s| !s.is_empty()),
            kind,
            None,
            p.ext.as_deref().filter(|s| !s.is_empty()),
            None,
            100,
        )
        .await
    {
        Ok(docs) => Json::<Vec<DocumentRecord>>(docs).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn api_search(
    State(state): State<ServerState>,
    headers: HeaderMap,
    Query(p): Query<SearchParams>,
) -> impl IntoResponse {
    if !check_auth(&headers, p.token.as_deref(), &state.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let text = p.q.unwrap_or_default().trim().to_string();
    if text.is_empty() {
        return Json::<Vec<SearchHit>>(Vec::new()).into_response();
    }

    let mode = match p.mode.as_deref() {
        Some("keyword") => SearchMode::Keyword,
        Some("semantic") => SearchMode::Semantic,
        _ => SearchMode::Hybrid,
    };
    let kind = parse_source_kind(p.kind.as_deref());
    let ext_opt = p.ext.filter(|s| !s.trim().is_empty());
    let src_opt = p.source_id.filter(|s| !s.trim().is_empty());

    let query = SearchQuery {
        text: text.clone(),
        filters: SearchFilters {
            source_ids: src_opt.clone().into_iter().collect(),
            source_kinds: kind.into_iter().collect(),
            extensions: ext_opt.clone().into_iter().collect(),
            modified_after: None,
            modified_before: None,
        },
        fuzzy: p.fuzzy.unwrap_or(true),
        mode,
        limit: 50,
        offset: 0,
    };

    let keyword_hits: Vec<RawSearchHit> = match mode {
        SearchMode::Keyword | SearchMode::Hybrid => {
            let engine = state.search_engine.clone();
            let q = query.clone();
            match tokio::task::spawn_blocking(move || engine.search(&q)).await {
                Ok(Ok(hits)) => hits,
                _ => Vec::new(),
            }
        }
        SearchMode::Semantic => Vec::new(),
    };

    let semantic_ranked: Vec<(String, f32)> = match mode {
        SearchMode::Semantic | SearchMode::Hybrid => {
            let rows = state
                .store
                .load_embeddings_filtered(src_opt.as_deref(), kind, ext_opt.as_deref(), None)
                .await
                .unwrap_or_default();
            let q_vec = state.embedder.embed(&text);
            let mut scored: Vec<(String, f32)> = rows
                .into_iter()
                .map(|(id, blob)| (id, cosine_similarity(&q_vec, &decode_vector(&blob))))
                .filter(|(_, sim)| *sim > 0.08)
                .collect();
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            scored.truncate(50);
            scored
        }
        SearchMode::Keyword => Vec::new(),
    };

    let combined = match mode {
        SearchMode::Keyword => keyword_hits,
        SearchMode::Semantic => {
            let max_sim = semantic_ranked.first().map(|(_, s)| *s).unwrap_or(1.0).max(1e-5);
            semantic_ranked
                .into_iter()
                .map(|(doc_id, sim)| RawSearchHit {
                    doc_id,
                    score: (sim / max_sim).clamp(0.0, 1.0),
                    snippet_html: None,
                })
                .collect()
        }
        SearchMode::Hybrid => reciprocal_rank_fusion(&keyword_hits, &semantic_ranked, 50),
    };

    let ids: Vec<String> = combined.iter().map(|h| h.doc_id.clone()).collect();
    let docs = state.store.get_documents_by_ids(&ids).await.unwrap_or_default();

    let hits: Vec<SearchHit> = combined
        .into_iter()
        .filter_map(|h| {
            docs.get(&h.doc_id).map(|doc| SearchHit {
                document: doc.clone(),
                score: h.score,
                snippet: h.snippet_html,
            })
        })
        .collect();

    Json(hits).into_response()
}

const MOBILE_MANIFEST_JSON: &str = r##"{
  "name": "Unified Search Companion",
  "short_name": "UnifiedSearch",
  "start_url": "/",
  "display": "standalone",
  "background_color": "#f8fafc",
  "theme_color": "#2563eb"
}"##;

const MOBILE_PWA_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />
  <meta name="apple-mobile-web-app-capable" content="yes" />
  <meta name="apple-mobile-web-app-status-bar-style" content="default" />
  <meta name="apple-mobile-web-app-title" content="UnifiedSearch" />
  <link rel="manifest" href="/manifest.json" />
  <title>Unified Search Companion</title>
  <style>
    *{box-sizing:border-box;margin:0;padding:0}
    body{font-family:-apple-system,BlinkMacSystemFont,"SF Pro Text",Inter,sans-serif;background:#f8fafc;color:#0f172a;padding-top:env(safe-area-inset-top);padding-bottom:env(safe-area-inset-bottom)}
    header{position:sticky;top:0;background:#fff;border-bottom:1px solid #e2e8f0;padding:12px 14px;z-index:10}
    .title-row{display:flex;justify-content:space-between;align-items:center;margin-bottom:8px}
    h1{font-size:16px;font-weight:700;color:#0f172a}
    .stat{font-size:11px;color:#64748b}
    .search-box{width:100%;padding:10px 12px;border-radius:10px;border:1px solid #cbd5e1;background:#f8fafc;font-size:16px;outline:none}
    .search-box:focus{border-color:#2563eb;background:#fff}
    .controls{display:flex;gap:6px;overflow-x:auto;margin-top:8px;padding-bottom:2px}
    .pill{padding:5px 10px;border-radius:999px;border:1px solid #cbd5e1;background:#fff;color:#475569;font-size:12px;font-weight:600;white-space:nowrap}
    .pill.active{background:#2563eb;color:#fff;border-color:#2563eb}
    select{padding:5px 8px;border-radius:8px;border:1px solid #cbd5e1;background:#eef2ff;color:#3730a3;font-size:12px;font-weight:600}
    main{padding:10px 14px;display:flex;flex-direction:column;gap:8px}
    .card{background:#fff;border:1px solid #e2e8f0;border-radius:12px;padding:12px;cursor:pointer}
    .card-top{display:flex;justify-content:space-between;gap:8px;align-items:flex-start}
    .name{font-size:14px;font-weight:600;word-break:break-word}
    .meta{font-size:11px;color:#64748b;margin-top:3px}
    .snip{font-size:12px;color:#334155;margin-top:6px;line-height:1.4}
    .snip b{background:#fef08a;padding:0 2px;border-radius:3px}
    .badge{background:#dbeafe;color:#1d4ed8;font-size:11px;font-weight:700;padding:2px 8px;border-radius:999px;white-space:nowrap}
    .sheet{position:fixed;inset:0;background:rgba(15,23,42,.5);display:none;align-items:flex-end;z-index:20}
    .sheet.open{display:flex}
    .sheet-body{width:100%;max-height:82vh;background:#fff;border-radius:16px 16px 0 0;padding:16px;overflow-y:auto}
    .preview{white-space:pre-wrap;word-break:break-word;font-size:13px;line-height:1.5;color:#334155;margin-top:10px;background:#f8fafc;padding:12px;border-radius:8px;border:1px solid #e2e8f0}
  </style>
</head>
<body>
  <header>
    <div class="title-row">
      <h1>Unified Search</h1>
      <span id="stat" class="stat">Connecting...</span>
    </div>
    <input id="q" class="search-box" type="search" placeholder="Search all desktop & cloud files..." />
    <div class="controls">
      <select id="mode">
        <option value="hybrid">Hybrid</option>
        <option value="keyword">Keyword</option>
        <option value="semantic">Semantic</option>
      </select>
      <button class="pill active" data-ext="">All</button>
      <button class="pill" data-ext="pdf">PDF</button>
      <button class="pill" data-ext="docx">DOCX</button>
      <button class="pill" data-ext="xlsx">XLSX</button>
      <button class="pill" data-ext="txt">TXT</button>
    </div>
  </header>
  <main id="list"></main>
  <div id="sheet" class="sheet" onclick="if(event.target===this)this.classList.remove('open')">
    <div class="sheet-body">
      <div style="display:flex;justify-content:space-between;align-items:center">
        <strong id="p-name" style="font-size:15px"></strong>
        <button class="pill" onclick="document.getElementById('sheet').classList.remove('open')">Close</button>
      </div>
      <div id="p-path" class="meta" style="margin-top:4px;word-break:break-all"></div>
      <pre id="p-text" class="preview"></pre>
    </div>
  </div>
  <script>
    const params = new URLSearchParams(location.search);
    const tok = params.get('token') || localStorage.getItem('us_token') || '';
    if (params.get('token')) localStorage.setItem('us_token', tok);
    let activeExt = '', timer = null;
    const hdr = { 'Authorization': 'Bearer ' + tok };

    async function loadStatus() {
      const r = await fetch('/api/status', { headers: hdr });
      if (!r.ok) { document.getElementById('stat').textContent = 'Auth required — rescan QR'; return; }
      const s = await r.json();
      document.getElementById('stat').textContent = `${s.documents_count} docs · ${s.indexed_count} indexed`;
    }

    function openPreview(doc) {
      document.getElementById('p-name').textContent = doc.name;
      document.getElementById('p-path').textContent = `${doc.source_kind.toUpperCase()} · ${doc.path}`;
      document.getElementById('p-text').textContent = doc.text_preview || 'No extracted text preview available.';
      document.getElementById('sheet').classList.add('open');
    }

    async function refresh() {
      const q = document.getElementById('q').value.trim();
      const mode = document.getElementById('mode').value;
      const list = document.getElementById('list');
      list.innerHTML = '';
      if (q) {
        const u = `/api/search?q=${encodeURIComponent(q)}&mode=${mode}&ext=${activeExt}`;
        const r = await fetch(u, { headers: hdr });
        if (!r.ok) return;
        const hits = await r.json();
        if (!hits.length) { list.innerHTML = '<div class="meta" style="text-align:center;padding:30px">No matches</div>'; return; }
        hits.forEach(h => {
          const el = document.createElement('div'); el.className = 'card';
          el.innerHTML = `<div class="card-top"><div class="name"></div><span class="badge">${Math.round(h.score*100)}%</span></div><div class="meta"></div>${h.snippet ? '<div class="snip">'+h.snippet+'</div>' : ''}`;
          el.querySelector('.name').textContent = h.document.name;
          el.querySelector('.meta').textContent = `${h.document.source_kind} · ${(h.document.size_bytes/1024).toFixed(1)} KB`;
          el.onclick = () => openPreview(h.document);
          list.appendChild(el);
        });
      } else {
        const r = await fetch(`/api/documents?ext=${activeExt}`, { headers: hdr });
        if (!r.ok) return;
        const docs = await r.json();
        docs.forEach(d => {
          const el = document.createElement('div'); el.className = 'card';
          el.innerHTML = `<div class="card-top"><div class="name"></div><span class="badge" style="background:#f1f5f9;color:#475569">${d.index_status}</span></div><div class="meta"></div>`;
          el.querySelector('.name').textContent = d.name;
          el.querySelector('.meta').textContent = `${d.source_kind} · ${(d.size_bytes/1024).toFixed(1)} KB`;
          el.onclick = () => openPreview(d);
          list.appendChild(el);
        });
      }
    }

    document.getElementById('q').addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(refresh, 180); });
    document.getElementById('mode').addEventListener('change', refresh);
    document.querySelectorAll('.pill[data-ext]').forEach(btn => {
      btn.addEventListener('click', () => {
        document.querySelectorAll('.pill[data-ext]').forEach(b => b.classList.remove('active'));
        btn.classList.add('active');
        activeExt = btn.dataset.ext;
        refresh();
      });
    });
    loadStatus(); refresh();
  </script>
</body>
</html>
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_qr_svg_for_companion_url() {
        let svg = render_qr_svg("http://192.168.1.10:42820/?token=abc123").unwrap();
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }

    #[test]
    fn validates_bearer_and_query_tokens() {
        let mut headers = HeaderMap::new();
        assert!(!check_auth(&headers, None, "secret123"));
        assert!(check_auth(&headers, Some("secret123"), "secret123"));

        headers.insert("authorization", "Bearer secret123".parse().unwrap());
        assert!(check_auth(&headers, None, "secret123"));
    }
}
