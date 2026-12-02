"use client";

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import {
  Check,
  Cloud,
  Copy,
  Database,
  ExternalLink,
  FileCode2,
  FileSpreadsheet,
  FileText,
  FolderOpen,
  HardDrive,
  Link2,
  Mail,
  PlugZap,
  RefreshCw,
  Search,
  Server,
  Sparkles,
  X,
} from "lucide-react";
import { formatBytes, formatDate, SOURCE_KIND_META } from "@/lib/format";
import type {
  DocumentRecord,
  PortalSession,
  SearchHit,
  SearchMode,
  SourceInfo,
  SourceKind,
  SystemStatus,
} from "@/lib/types";

interface InitialFilters {
  q: string;
  mode: SearchMode;
  fuzzy: boolean;
  sourceId: string;
  kind: string;
  ext: string;
}

interface PortalWorkspaceProps {
  initialSession: PortalSession;
  initialStatus: SystemStatus | null;
  initialSources: SourceInfo[];
  initialDocuments: DocumentRecord[];
  initialHits: SearchHit[];
  initialFilters: InitialFilters;
}

const QUICK_EXTS = ["ifc", "ids", "pdf", "xlsx", "docx", "eml", "md"];

function SourceIcon({
  kind,
  className = "h-4 w-4",
}: {
  kind: SourceKind;
  className?: string;
}) {
  switch (kind) {
    case "local_fs":
      return <HardDrive className={className} />;
    case "imap":
      return <Mail className={className} />;
    case "sftp":
      return <Server className={className} />;
    default:
      return <Cloud className={className} />;
  }
}

function FileIcon({
  ext,
  className = "h-4 w-4",
}: {
  ext: string | null;
  className?: string;
}) {
  const e = (ext ?? "").toLowerCase();
  if (e === "xlsx" || e === "xls" || e === "csv") {
    return <FileSpreadsheet className={`${className} text-emerald-400`} />;
  }
  if (e === "ifc" || e === "ids" || e === "xml" || e === "json") {
    return <FileCode2 className={`${className} text-indigo-400`} />;
  }
  if (e === "eml") {
    return <Mail className={`${className} text-amber-400`} />;
  }
  return <FileText className={`${className} text-sky-400`} />;
}

export function PortalWorkspace({
  initialSession,
  initialStatus,
  initialSources,
  initialDocuments,
  initialHits,
  initialFilters,
}: PortalWorkspaceProps) {
  const router = useRouter();
  const searchInputRef = useRef<HTMLInputElement>(null);

  const [session, setSession] = useState<PortalSession>(initialSession);
  const [status, setStatus] = useState<SystemStatus | null>(initialStatus);
  const [sources, setSources] = useState<SourceInfo[]>(initialSources);
  const [documents, setDocuments] =
    useState<DocumentRecord[]>(initialDocuments);
  const [hits, setHits] = useState<SearchHit[]>(initialHits);

  const [query, setQuery] = useState(initialFilters.q);
  const [mode, setMode] = useState<SearchMode>(initialFilters.mode);
  const [fuzzy, setFuzzy] = useState(initialFilters.fuzzy);
  const [sourceId, setSourceId] = useState(initialFilters.sourceId);
  const [kind, setKind] = useState(initialFilters.kind);
  const [ext, setExt] = useState(initialFilters.ext);

  const [selectedId, setSelectedId] = useState<string | null>(
    initialHits[0]?.document.id ?? initialDocuments[0]?.id ?? null,
  );
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(
    initialSession.error ?? null,
  );

  // Connection modal state
  const [connectOpen, setConnectOpen] = useState(false);
  const [companionUrlInput, setCompanionUrlInput] = useState(
    initialSession.companionUrl ?? "http://127.0.0.1:42820",
  );
  const [tokenInput, setTokenInput] = useState("");
  const [connectError, setConnectError] = useState<string | null>(null);
  const [connecting, setConnecting] = useState(false);

  // Copy feedback
  const [copiedKey, setCopiedKey] = useState<string | null>(null);

  const isSearching = query.trim().length > 0;

  const displayedItems = useMemo(() => {
    if (isSearching) {
      return hits.map((h) => ({
        doc: h.document,
        score: h.score,
        snippet: h.snippet,
      }));
    }
    return documents.map((doc) => ({
      doc,
      score: null as number | null,
      snippet: doc.text_preview ? doc.text_preview.slice(0, 180) : null,
    }));
  }, [isSearching, hits, documents]);

  const selectedItem = useMemo(() => {
    if (!selectedId) return displayedItems[0] ?? null;
    return (
      displayedItems.find((item) => item.doc.id === selectedId) ??
      displayedItems[0] ??
      null
    );
  }, [displayedItems, selectedId]);

  const syncUrl = useCallback(
    (next: {
      q: string;
      mode: SearchMode;
      fuzzy: boolean;
      sourceId: string;
      kind: string;
      ext: string;
    }) => {
      const sp = new URLSearchParams();
      if (next.q.trim()) sp.set("q", next.q.trim());
      if (next.mode !== "hybrid") sp.set("mode", next.mode);
      if (!next.fuzzy) sp.set("fuzzy", "false");
      if (next.sourceId) sp.set("source_id", next.sourceId);
      if (next.kind) sp.set("kind", next.kind);
      if (next.ext) sp.set("ext", next.ext);
      const qs = sp.toString();
      router.replace(qs ? `/?${qs}` : "/", { scroll: false });
    },
    [router],
  );

  const fetchResults = useCallback(
    async (opts: {
      q: string;
      mode: SearchMode;
      fuzzy: boolean;
      sourceId: string;
      kind: string;
      ext: string;
    }) => {
      setLoading(true);
      setError(null);
      try {
        const sp = new URLSearchParams();
        if (opts.sourceId) sp.set("source_id", opts.sourceId);
        if (opts.kind) sp.set("kind", opts.kind);
        if (opts.ext) sp.set("ext", opts.ext);

        if (opts.q.trim()) {
          sp.set("q", opts.q.trim());
          sp.set("mode", opts.mode);
          sp.set("fuzzy", String(opts.fuzzy));
          const res = await fetch(`/api/search?${sp.toString()}`, {
            cache: "no-store",
          });
          const data = await res.json();
          if (!res.ok) {
            throw new Error(data.error ?? "Search request failed");
          }
          setHits(data as SearchHit[]);
          if (Array.isArray(data) && data.length > 0) {
            setSelectedId(data[0].document.id);
          }
        } else {
          const res = await fetch(`/api/documents?${sp.toString()}`, {
            cache: "no-store",
          });
          const data = await res.json();
          if (!res.ok) {
            throw new Error(data.error ?? "Failed to load documents");
          }
          setHits([]);
          setDocuments(data as DocumentRecord[]);
          if (Array.isArray(data) && data.length > 0) {
            setSelectedId(data[0].id);
          }
        }
      } catch (err) {
        setError(err instanceof Error ? err.message : "Request failed");
      } finally {
        setLoading(false);
      }
    },
    [],
  );

  const refreshMetadata = useCallback(async () => {
    try {
      const [statusRes, sourcesRes] = await Promise.all([
        fetch("/api/status", { cache: "no-store" }),
        fetch("/api/sources", { cache: "no-store" }),
      ]);
      if (statusRes.ok) setStatus(await statusRes.json());
      if (sourcesRes.ok) setSources(await sourcesRes.json());
    } catch {
      // handled on next action
    }
  }, []);

  // Debounced search/filter trigger (skip very first SSR render)
  const isFirstRender = useRef(true);
  useEffect(() => {
    if (isFirstRender.current) {
      isFirstRender.current = false;
      return;
    }
    const timer = setTimeout(() => {
      const next = { q: query, mode, fuzzy, sourceId, kind, ext };
      syncUrl(next);
      fetchResults(next);
    }, 180);
    return () => clearTimeout(timer);
  }, [query, mode, fuzzy, sourceId, kind, ext, syncUrl, fetchResults]);

  // Keyboard shortcuts: Ctrl+K to focus search, ArrowUp/ArrowDown to navigate
  useEffect(() => {
    function onKeyDown(e: KeyboardEvent) {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        searchInputRef.current?.focus();
        searchInputRef.current?.select();
        return;
      }
      if (e.key === "Escape" && connectOpen) {
        setConnectOpen(false);
        return;
      }
      if (
        document.activeElement?.tagName === "INPUT" ||
        document.activeElement?.tagName === "TEXTAREA"
      ) {
        return;
      }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        if (displayedItems.length === 0) return;
        e.preventDefault();
        const curIdx = displayedItems.findIndex(
          (i) => i.doc.id === selectedItem?.doc.id,
        );
        const nextIdx =
          e.key === "ArrowDown"
            ? Math.min(displayedItems.length - 1, Math.max(0, curIdx + 1))
            : Math.max(0, curIdx - 1);
        setSelectedId(displayedItems[nextIdx].doc.id);
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [connectOpen, displayedItems, selectedItem]);

  async function handleCopy(key: string, text: string) {
    try {
      await navigator.clipboard.writeText(text);
      setCopiedKey(key);
      setTimeout(() => setCopiedKey(null), 1600);
    } catch {
      // ignore
    }
  }

  async function handleConnectLive(e: React.FormEvent) {
    e.preventDefault();
    setConnecting(true);
    setConnectError(null);
    try {
      const res = await fetch("/api/session", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          mode: "live",
          companionUrl: companionUrlInput,
          token: tokenInput,
        }),
      });
      const data = await res.json();
      if (!res.ok) {
        throw new Error(data.error ?? "Failed to connect");
      }
      setSession(data as PortalSession);
      setConnectOpen(false);
      setTokenInput("");
      await refreshMetadata();
      await fetchResults({ q: query, mode, fuzzy, sourceId, kind, ext });
    } catch (err) {
      setConnectError(
        err instanceof Error ? err.message : "Connection failed",
      );
    } finally {
      setConnecting(false);
    }
  }

  async function handleSwitchDemo() {
    setConnecting(true);
    setConnectError(null);
    try {
      const res = await fetch("/api/session", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ mode: "demo" }),
      });
      const data = await res.json();
      setSession(data as PortalSession);
      setConnectOpen(false);
      await refreshMetadata();
      await fetchResults({ q: query, mode, fuzzy, sourceId, kind, ext });
    } finally {
      setConnecting(false);
    }
  }

  const indexedPct =
    status && status.documents_count > 0
      ? Math.round((status.indexed_count / status.documents_count) * 100)
      : 0;

  return (
    <div className="flex min-h-screen flex-col bg-[#090d16] text-slate-100">
      {/* Top Navigation & Connection Header */}
      <header className="sticky top-0 z-20 border-b border-slate-800/80 bg-[#0b101d]/95 backdrop-blur">
        <div className="mx-auto flex max-w-[1600px] flex-wrap items-center justify-between gap-3 px-4 py-3">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-lg bg-indigo-600/20 text-indigo-400 ring-1 ring-indigo-500/40">
              <Database className="h-5 w-5" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h1 className="text-sm font-semibold tracking-tight text-white">
                  Unified Search Engine
                </h1>
                <span className="rounded-full border border-indigo-500/40 bg-indigo-500/10 px-2 py-0.5 text-[10px] font-medium text-indigo-300">
                  Next.js Web Portal
                </span>
              </div>
              <p className="text-xs text-slate-400">
                Distributed AEC-O Project Files • Server-Side BFF + Shareable
                Views
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {/* Session Status Pill */}
            <button
              type="button"
              onClick={() => setConnectOpen(true)}
              className={`inline-flex items-center gap-2 rounded-lg border px-3 py-1.5 text-xs font-medium transition ${
                session.mode === "live" && session.connected
                  ? "border-emerald-700/60 bg-emerald-950/50 text-emerald-300 hover:bg-emerald-950"
                  : "border-amber-700/60 bg-amber-950/40 text-amber-200 hover:bg-amber-950/70"
              }`}
            >
              <span
                className={`h-2 w-2 rounded-full ${
                  session.mode === "live" && session.connected
                    ? "bg-emerald-400"
                    : "bg-amber-400"
                }`}
              />
              {session.mode === "live"
                ? `Live: ${session.companionUrl ?? "Companion"}`
                : "Demo Sandbox Mode"}
              <PlugZap className="h-3.5 w-3.5 opacity-80" />
            </button>

            {/* Share Search URL */}
            <button
              type="button"
              onClick={() =>
                handleCopy(
                  "share-url",
                  typeof window !== "undefined" ? window.location.href : "",
                )
              }
              className="inline-flex items-center gap-1.5 rounded-lg border border-slate-700 bg-slate-800/70 px-3 py-1.5 text-xs font-medium text-slate-200 transition hover:bg-slate-800"
              title="Copy shareable URL for current search & filters"
            >
              {copiedKey === "share-url" ? (
                <>
                  <Check className="h-3.5 w-3.5 text-emerald-400" />
                  <span>Link Copied</span>
                </>
              ) : (
                <>
                  <Link2 className="h-3.5 w-3.5 text-slate-400" />
                  <span>Share View</span>
                </>
              )}
            </button>

            <button
              type="button"
              onClick={() => {
                refreshMetadata();
                fetchResults({ q: query, mode, fuzzy, sourceId, kind, ext });
              }}
              className="inline-flex items-center justify-center rounded-lg border border-slate-700 bg-slate-800/70 p-1.5 text-slate-300 transition hover:bg-slate-800 hover:text-white"
              title="Refresh data"
            >
              <RefreshCw
                className={`h-4 w-4 ${loading ? "animate-spin text-indigo-400" : ""}`}
              />
            </button>
          </div>
        </div>

        {/* Search & Mode Bar */}
        <div className="border-t border-slate-800/60 bg-[#0d1322]/90">
          <div className="mx-auto flex max-w-[1600px] flex-wrap items-center gap-3 px-4 py-2.5">
            <div className="relative min-w-[260px] flex-1">
              <Search className="pointer-events-none absolute top-1/2 left-3 h-4 w-4 -translate-y-1/2 text-slate-400" />
              <input
                ref={searchInputRef}
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search across Local, Box, Google Drive, OneDrive, IMAP & SFTP… (e.g. fire rating, C30/37, clash, grid B4)"
                className="w-full rounded-lg border border-slate-700/80 bg-slate-900/90 py-2 pr-16 pl-9 text-sm text-white placeholder-slate-500 outline-none transition focus:border-indigo-500 focus:ring-2 focus:ring-indigo-500/20"
              />
              {query ? (
                <button
                  type="button"
                  onClick={() => setQuery("")}
                  className="absolute top-1/2 right-2.5 -translate-y-1/2 rounded p-1 text-slate-400 hover:bg-slate-800 hover:text-white"
                  aria-label="Clear search"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              ) : (
                <kbd className="pointer-events-none absolute top-1/2 right-3 -translate-y-1/2 rounded border border-slate-700 bg-slate-800 px-1.5 py-0.5 text-[10px] font-medium text-slate-400">
                  Ctrl K
                </kbd>
              )}
            </div>

            {/* Search Mode Segmented Control */}
            <div className="flex items-center rounded-lg border border-slate-700/80 bg-slate-900/90 p-0.5 text-xs">
              {(["hybrid", "keyword", "semantic"] as SearchMode[]).map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => setMode(m)}
                  className={`inline-flex items-center gap-1 rounded-md px-2.5 py-1.5 font-medium capitalize transition ${
                    mode === m
                      ? "bg-indigo-600 text-white shadow-sm"
                      : "text-slate-400 hover:text-slate-200"
                  }`}
                >
                  {m === "hybrid" && <Sparkles className="h-3 w-3" />}
                  {m}
                </button>
              ))}
            </div>

            {/* Fuzzy Toggle */}
            <label className="inline-flex cursor-pointer items-center gap-2 rounded-lg border border-slate-700/80 bg-slate-900/90 px-3 py-1.5 text-xs text-slate-300 select-none">
              <input
                type="checkbox"
                checked={fuzzy}
                onChange={(e) => setFuzzy(e.target.checked)}
                className="h-3.5 w-3.5 accent-indigo-500"
              />
              <span>Fuzzy</span>
            </label>
          </div>
        </div>
      </header>

      {/* Error Banner */}
      {error && (
        <div className="mx-auto mt-3 w-full max-w-[1600px] px-4">
          <div className="flex items-center justify-between rounded-lg border border-rose-800/70 bg-rose-950/50 px-4 py-2.5 text-xs text-rose-200">
            <span>{error}</span>
            <button
              type="button"
              onClick={() => setConnectOpen(true)}
              className="rounded border border-rose-700 bg-rose-900/60 px-2.5 py-1 font-medium text-rose-100 hover:bg-rose-900"
            >
              Configure Connection
            </button>
          </div>
        </div>
      )}

      {/* Main 3-Pane Workspace */}
      <main className="mx-auto grid w-full max-w-[1600px] flex-1 grid-cols-1 gap-4 p-4 lg:grid-cols-12">
        {/* Left Sidebar: Index Health, Sources, File Type Facets */}
        <aside className="flex flex-col gap-4 lg:col-span-3">
          {/* Index Health Card */}
          <section className="rounded-xl border border-slate-800 bg-[#0d1322] p-4">
            <h2 className="text-xs font-semibold tracking-wider text-slate-400 uppercase">
              Index Health
            </h2>
            <div className="mt-3 grid grid-cols-3 gap-2 text-center">
              <div className="rounded-lg border border-slate-800 bg-slate-900/70 p-2.5">
                <div className="text-lg font-bold text-white">
                  {status?.sources_count ?? sources.length}
                </div>
                <div className="text-[11px] text-slate-400">Sources</div>
              </div>
              <div className="rounded-lg border border-slate-800 bg-slate-900/70 p-2.5">
                <div className="text-lg font-bold text-white">
                  {status?.documents_count ?? documents.length}
                </div>
                <div className="text-[11px] text-slate-400">Files</div>
              </div>
              <div className="rounded-lg border border-slate-800 bg-slate-900/70 p-2.5">
                <div className="text-lg font-bold text-emerald-400">
                  {indexedPct}%
                </div>
                <div className="text-[11px] text-slate-400">Indexed</div>
              </div>
            </div>
          </section>

          {/* Connected Sources */}
          <section className="rounded-xl border border-slate-800 bg-[#0d1322] p-4">
            <div className="flex items-center justify-between">
              <h2 className="text-xs font-semibold tracking-wider text-slate-400 uppercase">
                Connected Sources
              </h2>
              {(sourceId || kind) && (
                <button
                  type="button"
                  onClick={() => {
                    setSourceId("");
                    setKind("");
                  }}
                  className="text-[11px] text-indigo-400 hover:text-indigo-300"
                >
                  Reset
                </button>
              )}
            </div>

            <div className="mt-3 flex flex-col gap-1.5">
              <button
                type="button"
                onClick={() => {
                  setSourceId("");
                  setKind("");
                }}
                className={`flex items-center justify-between rounded-lg px-2.5 py-2 text-left text-xs transition ${
                  !sourceId && !kind
                    ? "bg-indigo-600/20 text-indigo-200 ring-1 ring-indigo-500/40"
                    : "text-slate-300 hover:bg-slate-800/70"
                }`}
              >
                <span className="flex items-center gap-2 font-medium">
                  <FolderOpen className="h-4 w-4 text-slate-400" />
                  All Distributed Sources
                </span>
                <span className="text-[11px] text-slate-400">
                  {sources.length}
                </span>
              </button>

              {sources.map((src) => {
                const active = sourceId === src.id;
                const meta = SOURCE_KIND_META[src.kind];
                return (
                  <button
                    key={src.id}
                    type="button"
                    onClick={() => {
                      setSourceId(active ? "" : src.id);
                      setKind("");
                    }}
                    className={`flex items-start gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs transition ${
                      active
                        ? "bg-indigo-600/20 text-white ring-1 ring-indigo-500/40"
                        : "text-slate-300 hover:bg-slate-800/70"
                    }`}
                  >
                    <SourceIcon
                      kind={src.kind}
                      className="mt-0.5 h-4 w-4 shrink-0 text-slate-400"
                    />
                    <div className="min-w-0 flex-1">
                      <div className="truncate font-medium">{src.name}</div>
                      <div className="mt-0.5 flex items-center gap-1.5 text-[10px] text-slate-500">
                        <span
                          className={`rounded border px-1.5 py-0.2 ${meta.badgeClass}`}
                        >
                          {meta.short}
                        </span>
                        <span className="truncate">
                          {src.last_synced_at
                            ? formatDate(src.last_synced_at)
                            : "Not synced"}
                        </span>
                      </div>
                    </div>
                  </button>
                );
              })}
            </div>
          </section>

          {/* File Type Facets */}
          <section className="rounded-xl border border-slate-800 bg-[#0d1322] p-4">
            <div className="flex items-center justify-between">
              <h2 className="text-xs font-semibold tracking-wider text-slate-400 uppercase">
                File Types
              </h2>
              {ext && (
                <button
                  type="button"
                  onClick={() => setExt("")}
                  className="text-[11px] text-indigo-400 hover:text-indigo-300"
                >
                  Clear
                </button>
              )}
            </div>
            <div className="mt-3 flex flex-wrap gap-1.5">
              {QUICK_EXTS.map((e) => {
                const active = ext.toLowerCase() === e;
                return (
                  <button
                    key={e}
                    type="button"
                    onClick={() => setExt(active ? "" : e)}
                    className={`rounded-md border px-2.5 py-1 text-xs font-medium uppercase transition ${
                      active
                        ? "border-indigo-500 bg-indigo-600/25 text-indigo-200"
                        : "border-slate-800 bg-slate-900/70 text-slate-300 hover:border-slate-700 hover:text-white"
                    }`}
                  >
                    .{e}
                  </button>
                );
              })}
            </div>
          </section>
        </aside>

        {/* Center Pane: Ranked Search Results / File Explorer */}
        <section className="flex flex-col overflow-hidden rounded-xl border border-slate-800 bg-[#0d1322] lg:col-span-5">
          <div className="flex items-center justify-between border-b border-slate-800 px-4 py-3">
            <div className="text-xs font-semibold tracking-wider text-slate-400 uppercase">
              {isSearching
                ? `Search Results (${displayedItems.length})`
                : `Indexed Documents (${displayedItems.length})`}
            </div>
            <div className="text-[11px] text-slate-500">
              {isSearching ? `${mode} • fuzzy ${fuzzy ? "on" : "off"}` : "Browse"}
            </div>
          </div>

          <div className="flex-1 divide-y divide-slate-800/70 overflow-y-auto">
            {displayedItems.length === 0 ? (
              <div className="flex flex-col items-center justify-center px-6 py-16 text-center">
                <Search className="h-8 w-8 text-slate-600" />
                <p className="mt-3 text-sm font-medium text-slate-300">
                  No matching documents found
                </p>
                <p className="mt-1 text-xs text-slate-500">
                  Try switching to Hybrid mode, enabling Fuzzy matching, or
                  clearing active source/type filters.
                </p>
              </div>
            ) : (
              displayedItems.map(({ doc, score, snippet }) => {
                const active = selectedItem?.doc.id === doc.id;
                const kindMeta = SOURCE_KIND_META[doc.source_kind];
                return (
                  <button
                    key={doc.id}
                    type="button"
                    onClick={() => setSelectedId(doc.id)}
                    className={`flex w-full flex-col gap-1.5 px-4 py-3.5 text-left transition ${
                      active
                        ? "bg-indigo-600/15 ring-1 ring-inset ring-indigo-500/40"
                        : "hover:bg-slate-800/40"
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-2">
                        <FileIcon
                          ext={doc.extension}
                          className="h-4 w-4 shrink-0"
                        />
                        <span className="truncate text-sm font-medium text-white">
                          {doc.name}
                        </span>
                      </div>
                      <div className="flex shrink-0 items-center gap-1.5">
                        {score !== null && (
                          <span className="rounded bg-indigo-500/20 px-1.5 py-0.5 text-[10px] font-semibold text-indigo-300">
                            {score.toFixed(2)}
                          </span>
                        )}
                        <span
                          className={`rounded border px-1.5 py-0.5 text-[10px] font-medium ${kindMeta.badgeClass}`}
                        >
                          {kindMeta.short}
                        </span>
                      </div>
                    </div>

                    <div className="truncate text-[11px] text-slate-500">
                      {doc.path}
                    </div>

                    {snippet && (
                      <p className="line-clamp-2 text-xs leading-relaxed text-slate-300">
                        {snippet}
                      </p>
                    )}

                    <div className="flex items-center gap-3 text-[11px] text-slate-500">
                      <span>{formatBytes(doc.size_bytes)}</span>
                      <span>•</span>
                      <span>{formatDate(doc.modified_at)}</span>
                      {doc.extension && (
                        <>
                          <span>•</span>
                          <span className="uppercase">.{doc.extension}</span>
                        </>
                      )}
                    </div>
                  </button>
                );
              })
            )}
          </div>
        </section>

        {/* Right Pane: Document Inspector & Deep-Link Preview */}
        <aside className="flex flex-col overflow-hidden rounded-xl border border-slate-800 bg-[#0d1322] lg:col-span-4">
          {selectedItem ? (
            <>
              <div className="border-b border-slate-800 p-4">
                <div className="flex items-start justify-between gap-2">
                  <div className="flex min-w-0 items-center gap-2.5">
                    <FileIcon
                      ext={selectedItem.doc.extension}
                      className="h-5 w-5 shrink-0"
                    />
                    <div className="min-w-0">
                      <h2 className="truncate text-sm font-semibold text-white">
                        {selectedItem.doc.name}
                      </h2>
                      <p className="mt-0.5 text-xs text-slate-400">
                        {SOURCE_KIND_META[selectedItem.doc.source_kind].label}
                      </p>
                    </div>
                  </div>
                  <span className="shrink-0 rounded-full border border-emerald-700/60 bg-emerald-950/60 px-2 py-0.5 text-[10px] font-medium text-emerald-300 uppercase">
                    {selectedItem.doc.index_status}
                  </span>
                </div>

                {/* Action Bar */}
                <div className="mt-3 flex flex-wrap items-center gap-2">
                  <Link
                    href={`/documents/${encodeURIComponent(selectedItem.doc.id)}`}
                    className="inline-flex items-center gap-1.5 rounded-md bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white transition hover:bg-indigo-500"
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    Open Deep Link
                  </Link>

                  <button
                    type="button"
                    onClick={() =>
                      handleCopy("doc-path", selectedItem.doc.path)
                    }
                    className="inline-flex items-center gap-1.5 rounded-md border border-slate-700 bg-slate-800/80 px-2.5 py-1.5 text-xs font-medium text-slate-200 transition hover:bg-slate-700"
                  >
                    {copiedKey === "doc-path" ? (
                      <>
                        <Check className="h-3.5 w-3.5 text-emerald-400" />
                        Copied Path
                      </>
                    ) : (
                      <>
                        <Copy className="h-3.5 w-3.5 text-slate-400" />
                        Copy Path
                      </>
                    )}
                  </button>
                </div>
              </div>

              {/* Metadata Grid */}
              <div className="grid grid-cols-2 gap-3 border-b border-slate-800 bg-slate-900/30 p-4 text-xs">
                <div>
                  <div className="text-[11px] text-slate-500">Size</div>
                  <div className="mt-0.5 font-medium text-slate-200">
                    {formatBytes(selectedItem.doc.size_bytes)}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-slate-500">Modified</div>
                  <div className="mt-0.5 font-medium text-slate-200">
                    {formatDate(selectedItem.doc.modified_at)}
                  </div>
                </div>
                <div className="col-span-2">
                  <div className="text-[11px] text-slate-500">Full Path</div>
                  <div className="mt-0.5 break-all font-mono text-[11px] text-slate-300">
                    {selectedItem.doc.path}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-slate-500">MIME Type</div>
                  <div className="mt-0.5 truncate font-mono text-[11px] text-slate-300">
                    {selectedItem.doc.mime_type ?? "—"}
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-slate-500">Content Hash</div>
                  <div className="mt-0.5 truncate font-mono text-[11px] text-slate-300">
                    {selectedItem.doc.content_hash ?? "—"}
                  </div>
                </div>
              </div>

              {/* Extracted Text Preview */}
              <div className="flex flex-1 flex-col overflow-hidden p-4">
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-xs font-semibold tracking-wider text-slate-400 uppercase">
                    Extracted Content Preview
                  </span>
                  {selectedItem.doc.extension && (
                    <span className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-[10px] text-slate-300 uppercase">
                      .{selectedItem.doc.extension}
                    </span>
                  )}
                </div>
                <pre className="flex-1 overflow-auto rounded-lg border border-slate-800 bg-[#070b14] p-3.5 font-mono text-xs leading-relaxed whitespace-pre-wrap text-slate-300">
                  {selectedItem.doc.text_preview ??
                    "No extracted text preview available for this file."}
                </pre>
              </div>
            </>
          ) : (
            <div className="flex flex-1 flex-col items-center justify-center p-8 text-center text-slate-500">
              <FileText className="h-8 w-8 text-slate-700" />
              <p className="mt-2 text-xs">
                Select a document to inspect its metadata and extracted content.
              </p>
            </div>
          )}
        </aside>
      </main>

      {/* Connect to Live Tauri Companion Modal */}
      {connectOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 backdrop-blur-sm">
          <div className="w-full max-w-md rounded-2xl border border-slate-700/80 bg-[#0e1526] p-6 shadow-2xl">
            <div className="flex items-start justify-between">
              <div>
                <h3 className="text-base font-semibold text-white">
                  Connect to Rust Companion Server
                </h3>
                <p className="mt-1 text-xs text-slate-400">
                  Start the LAN Companion in your Tauri desktop app, then paste
                  the URL &amp; pairing token (or the full QR URL). Credentials
                  are stored server-side in an{" "}
                  <code className="text-indigo-300">HttpOnly</code> cookie.
                </p>
              </div>
              <button
                type="button"
                onClick={() => setConnectOpen(false)}
                className="rounded-lg p-1 text-slate-400 hover:bg-slate-800 hover:text-white"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <form onSubmit={handleConnectLive} className="mt-5 space-y-4">
              <div>
                <label className="block text-xs font-medium text-slate-300">
                  Companion URL (or full QR link)
                </label>
                <input
                  type="text"
                  value={companionUrlInput}
                  onChange={(e) => setCompanionUrlInput(e.target.value)}
                  placeholder="http://127.0.0.1:42820 or http://192.168.1.10:42820/?token=..."
                  className="mt-1.5 w-full rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white placeholder-slate-500 outline-none focus:border-indigo-500"
                  required
                />
              </div>

              <div>
                <label className="block text-xs font-medium text-slate-300">
                  Pairing Token{" "}
                  <span className="text-slate-500">
                    (optional if included in URL)
                  </span>
                </label>
                <input
                  type="password"
                  value={tokenInput}
                  onChange={(e) => setTokenInput(e.target.value)}
                  placeholder="Paste per-session pairing token"
                  className="mt-1.5 w-full rounded-lg border border-slate-700 bg-slate-900 px-3 py-2 text-sm text-white placeholder-slate-500 outline-none focus:border-indigo-500"
                />
              </div>

              {connectError && (
                <div className="rounded-lg border border-rose-800/70 bg-rose-950/60 px-3 py-2 text-xs text-rose-200">
                  {connectError}
                </div>
              )}

              <div className="flex items-center justify-between gap-2 pt-2">
                <button
                  type="button"
                  onClick={handleSwitchDemo}
                  disabled={connecting}
                  className="rounded-lg border border-slate-700 bg-slate-800/80 px-3 py-2 text-xs font-medium text-slate-200 transition hover:bg-slate-700"
                >
                  Use Demo Sandbox
                </button>
                <button
                  type="submit"
                  disabled={connecting}
                  className="rounded-lg bg-indigo-600 px-4 py-2 text-xs font-semibold text-white transition hover:bg-indigo-500 disabled:opacity-50"
                >
                  {connecting ? "Verifying…" : "Connect Live"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
}
