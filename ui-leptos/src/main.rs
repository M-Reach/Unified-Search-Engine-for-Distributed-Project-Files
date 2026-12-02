mod tauri;

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Serialize;
use unified_search_core::{
    DocumentRecord, FolderRecord, SearchFilters, SearchHit, SearchMode, SearchQuery, SourceInfo,
    SourceKind, SystemStatus,
};

const QUICK_EXTS: &[&str] = &["pdf", "docx", "xlsx", "txt", "md"];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListFoldersArgs {
    source_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ListDocsArgs {
    source_id: Option<String>,
    source_kind: Option<SourceKind>,
    folder_id: Option<String>,
    extension: Option<String>,
    search_text: Option<String>,
    limit: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchArgs {
    query: SearchQuery,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AddLocalArgs {
    name: Option<String>,
    root_path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SourceIdArgs {
    source_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BoxTokenArgs {
    access_token: String,
    source_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImapArgs {
    host: String,
    port: Option<u16>,
    username: String,
    password: String,
    mailbox: Option<String>,
    max_messages: Option<u32>,
    source_name: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SftpArgs {
    host: String,
    port: Option<u16>,
    username: String,
    password: String,
    remote_path: Option<String>,
    source_name: Option<String>,
}

fn format_bytes(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < units.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", units[idx])
    }
}

fn source_label(kind: SourceKind) -> &'static str {
    match kind {
        SourceKind::LocalFs => "Local",
        SourceKind::Box => "Box Cloud",
        SourceKind::Imap => "Email (IMAP)",
        SourceKind::Sftp => "NAS / SFTP",
    }
}

#[component]
fn App() -> impl IntoView {
    let (query, set_query) = signal(String::new());
    let (fuzzy, set_fuzzy) = signal(true);
    let (search_mode, set_search_mode) = signal(SearchMode::Hybrid);
    let (selected_ext, set_selected_ext) = signal::<Option<String>>(None);
    let (source_kind_filter, set_source_kind_filter) = signal::<Option<SourceKind>>(None);
    let (selected_source_id, set_selected_source_id) = signal::<Option<String>>(None);
    let (selected_folder_id, set_selected_folder_id) = signal::<Option<String>>(None);

    let (sources, set_sources) = signal::<Vec<SourceInfo>>(Vec::new());
    let (folders, set_folders) = signal::<Vec<FolderRecord>>(Vec::new());
    let (documents, set_documents) = signal::<Vec<DocumentRecord>>(Vec::new());
    let (search_hits, set_search_hits) = signal::<Vec<SearchHit>>(Vec::new());
    let (selected_doc, set_selected_doc) = signal::<Option<DocumentRecord>>(None);
    let (status, set_status) = signal::<Option<SystemStatus>>(None);
    let (error_msg, set_error_msg) = signal::<Option<String>>(None);

    // Connect modals
    let (modal, set_modal) = signal::<Option<&'static str>>(None);
    let (box_token, set_box_token) = signal(String::new());
    let (imap_host, set_imap_host) = signal("imap.gmail.com".to_string());
    let (imap_user, set_imap_user) = signal(String::new());
    let (imap_pass, set_imap_pass) = signal(String::new());
    let (sftp_host, set_sftp_host) = signal(String::new());
    let (sftp_user, set_sftp_user) = signal(String::new());
    let (sftp_pass, set_sftp_pass) = signal(String::new());
    let (sftp_path, set_sftp_path) = signal("/projects".to_string());

    let fetch_results = move || {
        let q = query.get().trim().to_string();
        let fz = fuzzy.get();
        let mode = search_mode.get();
        let ext = selected_ext.get();
        let sk = source_kind_filter.get();
        let sid = selected_source_id.get();
        let fid = selected_folder_id.get();

        spawn_local(async move {
            if !q.is_empty() {
                let sq = SearchQuery {
                    text: q,
                    filters: SearchFilters {
                        source_ids: sid.into_iter().collect(),
                        source_kinds: sk.into_iter().collect(),
                        extensions: ext.into_iter().collect(),
                        modified_after: None,
                        modified_before: None,
                    },
                    fuzzy: fz,
                    mode,
                    limit: 100,
                    offset: 0,
                };
                match tauri::tauri_invoke::<_, Vec<SearchHit>>("search_documents", &SearchArgs { query: sq }).await {
                    Ok(hits) => set_search_hits.set(hits),
                    Err(e) => set_error_msg.set(Some(e)),
                }
            } else {
                set_search_hits.set(Vec::new());
                let args = ListDocsArgs {
                    source_id: sid,
                    source_kind: sk,
                    folder_id: fid,
                    extension: ext,
                    search_text: None,
                    limit: Some(250),
                };
                match tauri::tauri_invoke::<_, Vec<DocumentRecord>>("list_documents", &args).await {
                    Ok(docs) => set_documents.set(docs),
                    Err(e) => set_error_msg.set(Some(e)),
                }
            }
        });
    };

    let refresh_all = move || {
        spawn_local(async move {
            if let Ok(st) = tauri::tauri_invoke_no_args::<SystemStatus>("get_system_status").await {
                set_status.set(Some(st));
            }
            if let Ok(srcs) = tauri::tauri_invoke_no_args::<Vec<SourceInfo>>("list_sources").await {
                set_sources.set(srcs);
            }
            if let Ok(flds) = tauri::tauri_invoke::<_, Vec<FolderRecord>>(
                "list_folders",
                &ListFoldersArgs { source_id: None },
            )
            .await
            {
                set_folders.set(flds);
            }
            fetch_results();
        });
    };

    // Initial load
    Effect::new(move |_| {
        refresh_all();
    });

    let on_add_local = move |_| {
        spawn_local(async move {
            match tauri::pick_directory().await {
                Ok(Some(path)) => {
                    let args = AddLocalArgs {
                        name: None,
                        root_path: path,
                    };
                    match tauri::tauri_invoke::<_, SourceInfo>("add_local_source", &args).await {
                        Ok(src) => {
                            set_selected_source_id.set(Some(src.id));
                            set_selected_folder_id.set(None);
                            refresh_all();
                        }
                        Err(e) => set_error_msg.set(Some(e)),
                    }
                }
                Ok(None) => {}
                Err(e) => set_error_msg.set(Some(e)),
            }
        });
    };

    let is_search_mode = move || !query.get().trim().is_empty();

    view! {
        <div class="app-shell">
            // Top search bar & filters
            <header class="topbar">
                <input
                    class="search-input"
                    type="text"
                    placeholder="Full-text & semantic search across all sources..."
                    prop:value=move || query.get()
                    on:input=move |ev| {
                        set_query.set(event_target_value(&ev));
                        fetch_results();
                    }
                />

                {QUICK_EXTS.iter().map(|&ext| {
                    let ext_str = ext.to_string();
                    let ext_click = ext_str.clone();
                    let ext_check = ext_str.clone();
                    view! {
                        <button
                            class=move || if selected_ext.get().as_deref() == Some(ext_check.as_str()) { "chip active" } else { "chip" }
                            on:click=move |_| {
                                if selected_ext.get().as_deref() == Some(ext_click.as_str()) {
                                    set_selected_ext.set(None);
                                } else {
                                    set_selected_ext.set(Some(ext_click.clone()));
                                }
                                fetch_results();
                            }
                        >
                            {ext.to_uppercase()}
                        </button>
                    }
                }).collect_view()}

                <select
                    class="select-ctrl"
                    on:change=move |ev| {
                        let v = event_target_value(&ev);
                        let m = match v.as_str() {
                            "keyword" => SearchMode::Keyword,
                            "semantic" => SearchMode::Semantic,
                            _ => SearchMode::Hybrid,
                        };
                        set_search_mode.set(m);
                        if is_search_mode() { fetch_results(); }
                    }
                >
                    <option value="hybrid" selected=true>"Hybrid (BM25 + Vector)"</option>
                    <option value="keyword">"Keyword + Fuzzy"</option>
                    <option value="semantic">"Semantic Vectors"</option>
                </select>

                <button
                    class=move || if fuzzy.get() { "chip active" } else { "chip" }
                    on:click=move |_| {
                        set_fuzzy.update(|f| *f = !*f);
                        if is_search_mode() { fetch_results(); }
                    }
                >
                    "Fuzzy"
                </button>

                <button class="btn" on:click=move |_| refresh_all()>"Refresh"</button>
            </header>

            {move || error_msg.get().map(|msg| view! {
                <div class="error-bar">
                    <span>{msg}</span>
                    <button class="btn" on:click=move |_| set_error_msg.set(None)>"Dismiss"</button>
                </div>
            })}

            // 3-pane workspace
            <main class="workspace">
                // Left sidebar
                <aside class="sidebar">
                    <div class="section-label">"Sources (SurrealDB)"</div>
                    <div class="connect-grid">
                        <button class="btn btn-primary" on:click=on_add_local>"+ Folder"</button>
                        <button class="btn" on:click=move |_| set_modal.set(Some("box"))>"+ Box"</button>
                        <button class="btn" on:click=move |_| set_modal.set(Some("imap"))>"+ Email"</button>
                        <button class="btn" on:click=move |_| set_modal.set(Some("sftp"))>"+ NAS"</button>
                    </div>

                    <div style="display:flex;gap:4px;margin-bottom:8px;flex-wrap:wrap">
                        <button
                            class=move || if source_kind_filter.get().is_none() { "chip active" } else { "chip" }
                            on:click=move |_| { set_source_kind_filter.set(None); fetch_results(); }
                        >"All"</button>
                        <button
                            class=move || if source_kind_filter.get() == Some(SourceKind::LocalFs) { "chip active" } else { "chip" }
                            on:click=move |_| { set_source_kind_filter.set(Some(SourceKind::LocalFs)); fetch_results(); }
                        >"Local"</button>
                        <button
                            class=move || if source_kind_filter.get() == Some(SourceKind::Box) { "chip active" } else { "chip" }
                            on:click=move |_| { set_source_kind_filter.set(Some(SourceKind::Box)); fetch_results(); }
                        >"Box"</button>
                        <button
                            class=move || if source_kind_filter.get() == Some(SourceKind::Imap) { "chip active" } else { "chip" }
                            on:click=move |_| { set_source_kind_filter.set(Some(SourceKind::Imap)); fetch_results(); }
                        >"Email"</button>
                        <button
                            class=move || if source_kind_filter.get() == Some(SourceKind::Sftp) { "chip active" } else { "chip" }
                            on:click=move |_| { set_source_kind_filter.set(Some(SourceKind::Sftp)); fetch_results(); }
                        >"NAS"</button>
                    </div>

                    <button
                        class=move || if selected_source_id.get().is_none() { "source-item active" } else { "source-item" }
                        on:click=move |_| {
                            set_selected_source_id.set(None);
                            set_selected_folder_id.set(None);
                            fetch_results();
                        }
                    >
                        "All Sources"
                    </button>

                    <For
                        each=move || sources.get()
                        key=|s| s.id.clone()
                        children=move |src| {
                            let sid_select = src.id.clone();
                            let sid_active = src.id.clone();
                            let sid_del = src.id.clone();
                            let sid_folders = src.id.clone();
                            view! {
                                <div>
                                    <div style="display:flex;align-items:center;gap:4px">
                                        <button
                                            class=move || if selected_source_id.get().as_deref() == Some(sid_active.as_str()) && selected_folder_id.get().is_none() { "source-item active" } else { "source-item" }
                                            on:click=move |_| {
                                                set_selected_source_id.set(Some(sid_select.clone()));
                                                set_selected_folder_id.set(None);
                                                fetch_results();
                                            }
                                        >
                                            <span>{src.name.clone()}</span>
                                        </button>
                                        <button
                                            class="btn"
                                            style="padding:2px 6px;font-size:10px"
                                            on:click=move |_| {
                                                let id = sid_del.clone();
                                                spawn_local(async move {
                                                    let _ = tauri::tauri_invoke::<_, ()>("remove_source", &SourceIdArgs { source_id: id }).await;
                                                    refresh_all();
                                                });
                                            }
                                        >"×"</button>
                                    </div>
                                    <div class="folder-list">
                                        <For
                                            each={move || {
                                                folders
                                                    .get()
                                                    .into_iter()
                                                    .filter(|f| f.source_id == sid_folders && f.parent_id.is_none())
                                                    .collect::<Vec<_>>()
                                            }}
                                            key=|f| f.id.clone()
                                            children=move |folder| {
                                                let fid = folder.id.clone();
                                                let fid_act = folder.id.clone();
                                                let fsid = folder.source_id.clone();
                                                view! {
                                                    <button
                                                        class=move || if selected_folder_id.get().as_deref() == Some(fid_act.as_str()) { "folder-item active" } else { "folder-item" }
                                                        on:click=move |_| {
                                                            set_selected_source_id.set(Some(fsid.clone()));
                                                            set_selected_folder_id.set(Some(fid.clone()));
                                                            fetch_results();
                                                        }
                                                    >
                                                        {folder.name}
                                                    </button>
                                                }
                                            }
                                        />
                                    </div>
                                </div>
                            }
                        }
                    />
                </aside>

                // Center results / explorer pane
                <section class="center-pane">
                    <div class="pane-header">
                        <span>{move || if is_search_mode() { format!("Search Results for \"{}\"", query.get().trim()) } else { "Documents".to_string() }}</span>
                        <span>{move || if is_search_mode() { format!("{} matches", search_hits.get().len()) } else { format!("{} shown", documents.get().len()) }}</span>
                    </div>

                    {move || if is_search_mode() {
                        let hits = search_hits.get();
                        if hits.is_empty() {
                            view! { <div class="empty-state">"No matching documents found."</div> }.into_any()
                        } else {
                            view! {
                                <div>
                                    {hits.into_iter().map(|hit| {
                                        let doc_click = hit.document.clone();
                                        let doc_id = hit.document.id.clone();
                                        let pct = format!("{}%", (hit.score * 100.0).round() as i32);
                                        view! {
                                            <button
                                                class=move || if selected_doc.get().as_ref().map(|d| d.id.as_str()) == Some(doc_id.as_str()) { "doc-row selected" } else { "doc-row" }
                                                on:click=move |_| set_selected_doc.set(Some(doc_click.clone()))
                                            >
                                                <div style="min-width:0;flex:1">
                                                    <div class="doc-title">{hit.document.name.clone()}</div>
                                                    <div class="doc-meta">{format!("{} · {}", source_label(hit.document.source_kind), format_bytes(hit.document.size_bytes))}</div>
                                                    {hit.snippet.map(|html| view! { <div class="doc-snippet" inner_html=html></div> })}
                                                </div>
                                                <span class="badge score">{pct}</span>
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    } else {
                        let docs = documents.get();
                        if docs.is_empty() {
                            view! { <div class="empty-state">"Add a local folder, Box, Email, or NAS source from the sidebar."</div> }.into_any()
                        } else {
                            view! {
                                <div>
                                    {docs.into_iter().map(|doc| {
                                        let doc_click = doc.clone();
                                        let doc_id = doc.id.clone();
                                        let status_str = doc.index_status.as_str();
                                        let badge_cls = if status_str == "indexed" { "badge indexed" } else { "badge" };
                                        view! {
                                            <button
                                                class=move || if selected_doc.get().as_ref().map(|d| d.id.as_str()) == Some(doc_id.as_str()) { "doc-row selected" } else { "doc-row" }
                                                on:click=move |_| set_selected_doc.set(Some(doc_click.clone()))
                                            >
                                                <div style="min-width:0;flex:1">
                                                    <div class="doc-title">{doc.name.clone()}</div>
                                                    <div class="doc-meta">{format!("{} · {}", source_label(doc.source_kind), format_bytes(doc.size_bytes))}</div>
                                                </div>
                                                <span class=badge_cls>{status_str}</span>
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            }.into_any()
                        }
                    }}
                </section>

                // Right preview pane
                <aside class="preview-pane">
                    <div class="section-label">"Preview"</div>
                    {move || match selected_doc.get() {
                        Some(doc) => {
                            let open_doc = doc.clone();
                            let reveal_path = doc.path.clone();
                            let is_local = doc.source_kind == SourceKind::LocalFs;
                            let can_open = is_local || doc.source_kind == SourceKind::Box;
                            view! {
                                <div class="card">
                                    <div class="doc-title" style="word-break:break-word">{doc.name.clone()}</div>
                                    <div class="doc-meta" style="word-break:break-all;margin-bottom:10px">{doc.path.clone()}</div>
                                    <div style="font-size:12px;color:#475569;display:grid;grid-template-columns:80px 1fr;gap:4px">
                                        <span>"Source:"</span><strong>{source_label(doc.source_kind)}</strong>
                                        <span>"Size:"</span><span>{format_bytes(doc.size_bytes)}</span>
                                        <span>"Status:"</span><span>{doc.index_status.as_str()}</span>
                                    </div>
                                </div>

                                <div style="display:flex;gap:6px;flex-wrap:wrap">
                                    {can_open.then(|| view! {
                                        <button class="btn" on:click=move |_| {
                                            let d = open_doc.clone();
                                            spawn_local(async move {
                                                let res = if d.source_kind == SourceKind::Box {
                                                    if let Some(eid) = d.external_id {
                                                        tauri::open_external_url(&format!("https://app.box.com/file/{eid}")).await
                                                    } else { Ok(()) }
                                                } else {
                                                    tauri::open_local_path(&d.path).await
                                                };
                                                if let Err(e) = res { set_error_msg.set(Some(e)); }
                                            });
                                        }>"Open"</button>
                                    })}
                                    {is_local.then(|| view! {
                                        <button class="btn" on:click=move |_| {
                                            let p = reveal_path.clone();
                                            spawn_local(async move {
                                                if let Err(e) = tauri::reveal_in_explorer(&p).await {
                                                    set_error_msg.set(Some(e));
                                                }
                                            });
                                        }>"Show in Explorer"</button>
                                    })}
                                </div>

                                <div class="card" style="flex:1">
                                    <div class="section-label">"Extracted Text"</div>
                                    <pre class="preview-text">
                                        {doc.text_preview.unwrap_or_else(|| "No extracted text preview available yet.".to_string())}
                                    </pre>
                                </div>
                            }.into_any()
                        }
                        None => view! { <div class="empty-state">"Select a document to preview its metadata and extracted content."</div> }.into_any(),
                    }}
                </aside>
            </main>

            // Bottom status bar
            <footer class="statusbar">
                <div>
                    {move || match status.get() {
                        Some(st) => format!("Sources: {} · Documents: {} · Indexed: {}", st.sources_count, st.documents_count, st.indexed_count),
                        None => "Connecting to Rust backend...".to_string(),
                    }}
                </div>
                <div>"All-Rust Stack: Tauri 2 · Leptos WASM · SurrealDB · Tantivy · Extractous"</div>
            </footer>

            // Simple connector modals (Box Token / IMAP / SFTP)
            {move || match modal.get() {
                Some("box") => view! {
                    <div class="modal-backdrop">
                        <div class="modal">
                            <h3>"Connect Box Cloud (Developer Token)"</h3>
                            <input class="field-input" type="password" placeholder="Paste Box Developer Token"
                                prop:value=move || box_token.get()
                                on:input=move |ev| set_box_token.set(event_target_value(&ev)) />
                            <div style="display:flex;justify-content:flex-end;gap:8px">
                                <button class="btn" on:click=move |_| set_modal.set(None)>"Cancel"</button>
                                <button class="btn btn-primary" on:click=move |_| {
                                    let tok = box_token.get();
                                    spawn_local(async move {
                                        match tauri::tauri_invoke::<_, SourceInfo>("connect_box_token", &BoxTokenArgs { access_token: tok, source_name: None }).await {
                                            Ok(_) => { set_modal.set(None); refresh_all(); }
                                            Err(e) => set_error_msg.set(Some(e)),
                                        }
                                    });
                                }>"Connect"</button>
                            </div>
                        </div>
                    </div>
                }.into_any(),
                Some("imap") => view! {
                    <div class="modal-backdrop">
                        <div class="modal">
                            <h3>"Connect Email (IMAP)"</h3>
                            <input class="field-input" type="text" placeholder="IMAP Host (e.g. imap.gmail.com)"
                                prop:value=move || imap_host.get()
                                on:input=move |ev| set_imap_host.set(event_target_value(&ev)) />
                            <input class="field-input" type="email" placeholder="Username / Email"
                                prop:value=move || imap_user.get()
                                on:input=move |ev| set_imap_user.set(event_target_value(&ev)) />
                            <input class="field-input" type="password" placeholder="App Password"
                                prop:value=move || imap_pass.get()
                                on:input=move |ev| set_imap_pass.set(event_target_value(&ev)) />
                            <div style="display:flex;justify-content:flex-end;gap:8px">
                                <button class="btn" on:click=move |_| set_modal.set(None)>"Cancel"</button>
                                <button class="btn btn-primary" on:click=move |_| {
                                    let args = ImapArgs {
                                        host: imap_host.get(), port: Some(993),
                                        username: imap_user.get(), password: imap_pass.get(),
                                        mailbox: Some("INBOX".to_string()), max_messages: Some(100), source_name: None,
                                    };
                                    spawn_local(async move {
                                        match tauri::tauri_invoke::<_, SourceInfo>("connect_imap_source", &args).await {
                                            Ok(_) => { set_modal.set(None); refresh_all(); }
                                            Err(e) => set_error_msg.set(Some(e)),
                                        }
                                    });
                                }>"Connect"</button>
                            </div>
                        </div>
                    </div>
                }.into_any(),
                Some("sftp") => view! {
                    <div class="modal-backdrop">
                        <div class="modal">
                            <h3>"Connect NAS / SFTP"</h3>
                            <input class="field-input" type="text" placeholder="Host / IP"
                                prop:value=move || sftp_host.get()
                                on:input=move |ev| set_sftp_host.set(event_target_value(&ev)) />
                            <input class="field-input" type="text" placeholder="Username"
                                prop:value=move || sftp_user.get()
                                on:input=move |ev| set_sftp_user.set(event_target_value(&ev)) />
                            <input class="field-input" type="password" placeholder="Password"
                                prop:value=move || sftp_pass.get()
                                on:input=move |ev| set_sftp_pass.set(event_target_value(&ev)) />
                            <input class="field-input" type="text" placeholder="Remote Path (/projects)"
                                prop:value=move || sftp_path.get()
                                on:input=move |ev| set_sftp_path.set(event_target_value(&ev)) />
                            <div style="display:flex;justify-content:flex-end;gap:8px">
                                <button class="btn" on:click=move |_| set_modal.set(None)>"Cancel"</button>
                                <button class="btn btn-primary" on:click=move |_| {
                                    let args = SftpArgs {
                                        host: sftp_host.get(), port: Some(22),
                                        username: sftp_user.get(), password: sftp_pass.get(),
                                        remote_path: Some(sftp_path.get()), source_name: None,
                                    };
                                    spawn_local(async move {
                                        match tauri::tauri_invoke::<_, SourceInfo>("connect_sftp_source", &args).await {
                                            Ok(_) => { set_modal.set(None); refresh_all(); }
                                            Err(e) => set_error_msg.set(Some(e)),
                                        }
                                    });
                                }>"Connect"</button>
                            </div>
                        </div>
                    </div>
                }.into_any(),
                _ => view! { <span /> }.into_any(),
            }}
        </div>
    }
}

fn main() {
    leptos::mount::mount_to_body(App);
}
