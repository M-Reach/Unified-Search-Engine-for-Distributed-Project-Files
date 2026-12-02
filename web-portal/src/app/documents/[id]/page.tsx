import Link from "next/link";
import { notFound } from "next/navigation";
import { ArrowLeft, Database, FileText } from "lucide-react";
import { CopyButton } from "@/components/CopyButton";
import { fetchCompanionJson, getCompanionConnection } from "@/lib/companion";
import { getDemoDocumentById } from "@/lib/demo-data";
import { formatBytes, formatDate, SOURCE_KIND_META } from "@/lib/format";
import type { DocumentRecord } from "@/lib/types";

export const dynamic = "force-dynamic";

export default async function DocumentDetailPage({
  params,
}: {
  params: Promise<{ id: string }>;
}) {
  const { id } = await params;
  const decodedId = decodeURIComponent(id);
  const conn = await getCompanionConnection();

  let doc: DocumentRecord | null = null;
  if (conn.mode === "demo") {
    doc = getDemoDocumentById(decodedId);
  } else {
    const res = await fetchCompanionJson<DocumentRecord[]>(
      conn,
      "/api/documents",
    );
    if (res.ok) {
      doc = res.data.find((d) => d.id === decodedId) ?? null;
    }
  }

  if (!doc) {
    notFound();
  }

  const kindMeta = SOURCE_KIND_META[doc.source_kind];

  return (
    <div className="min-h-screen bg-[#090d16] text-slate-100">
      <header className="border-b border-slate-800/80 bg-[#0b101d]">
        <div className="mx-auto flex max-w-5xl items-center justify-between px-4 py-3.5">
          <Link
            href="/"
            className="inline-flex items-center gap-2 text-xs font-medium text-slate-300 transition hover:text-white"
          >
            <ArrowLeft className="h-4 w-4" />
            Back to Unified Search Portal
          </Link>
          <div className="flex items-center gap-2 text-xs text-slate-400">
            <Database className="h-4 w-4 text-indigo-400" />
            <span>
              {conn.mode === "live"
                ? `Live Companion (${conn.url})`
                : "Demo Sandbox"}
            </span>
          </div>
        </div>
      </header>

      <main className="mx-auto max-w-5xl space-y-6 px-4 py-8">
        <div className="rounded-2xl border border-slate-800 bg-[#0d1322] p-6">
          <div className="flex flex-wrap items-start justify-between gap-4">
            <div className="flex items-start gap-3">
              <div className="flex h-11 w-11 shrink-0 items-center justify-center rounded-xl bg-indigo-500/15 text-indigo-400 ring-1 ring-indigo-500/30">
                <FileText className="h-5 w-5" />
              </div>
              <div>
                <h1 className="text-lg font-semibold text-white">{doc.name}</h1>
                <div className="mt-1.5 flex flex-wrap items-center gap-2 text-xs">
                  <span
                    className={`rounded border px-2 py-0.5 font-medium ${kindMeta.badgeClass}`}
                  >
                    {kindMeta.label}
                  </span>
                  <span className="rounded-full border border-emerald-700/60 bg-emerald-950/60 px-2 py-0.5 text-[11px] font-medium text-emerald-300 uppercase">
                    {doc.index_status}
                  </span>
                  {doc.extension && (
                    <span className="rounded bg-slate-800 px-2 py-0.5 font-mono text-[11px] text-slate-300 uppercase">
                      .{doc.extension}
                    </span>
                  )}
                </div>
              </div>
            </div>

            <CopyButton value={doc.path} label="Copy File Path" />
          </div>

          <dl className="mt-6 grid grid-cols-1 gap-4 border-t border-slate-800 pt-5 text-xs sm:grid-cols-3">
            <div>
              <dt className="text-slate-500">Size</dt>
              <dd className="mt-1 font-medium text-slate-200">
                {formatBytes(doc.size_bytes)}
              </dd>
            </div>
            <div>
              <dt className="text-slate-500">Last Modified</dt>
              <dd className="mt-1 font-medium text-slate-200">
                {formatDate(doc.modified_at)}
              </dd>
            </div>
            <div>
              <dt className="text-slate-500">MIME Type</dt>
              <dd className="mt-1 font-mono text-slate-300">
                {doc.mime_type ?? "—"}
              </dd>
            </div>
            <div className="sm:col-span-3">
              <dt className="text-slate-500">Distributed Path</dt>
              <dd className="mt-1 break-all rounded-lg border border-slate-800 bg-slate-900/70 px-3 py-2 font-mono text-slate-200">
                {doc.path}
              </dd>
            </div>
          </dl>
        </div>

        <section className="rounded-2xl border border-slate-800 bg-[#0d1322] p-6">
          <h2 className="text-xs font-semibold tracking-wider text-slate-400 uppercase">
            Extracted Full-Text Preview
          </h2>
          <pre className="mt-3 overflow-x-auto rounded-xl border border-slate-800 bg-[#070b14] p-4 font-mono text-xs leading-relaxed whitespace-pre-wrap text-slate-200">
            {doc.text_preview ??
              "No extracted text preview is stored for this document."}
          </pre>
        </section>
      </main>
    </div>
  );
}
