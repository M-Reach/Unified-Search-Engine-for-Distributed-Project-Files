import { PortalWorkspace } from "@/components/PortalWorkspace";
import { fetchCompanionJson, getCompanionConnection } from "@/lib/companion";
import {
  DEMO_SOURCES,
  filterDemoDocuments,
  getDemoStatus,
  searchDemoDocuments,
} from "@/lib/demo-data";
import type {
  DocumentRecord,
  PortalSession,
  SearchHit,
  SearchMode,
  SourceInfo,
  SystemStatus,
} from "@/lib/types";

export const dynamic = "force-dynamic";

interface HomePageProps {
  searchParams: Promise<Record<string, string | string[] | undefined>>;
}

function firstParam(val: string | string[] | undefined): string {
  if (Array.isArray(val)) return val[0] ?? "";
  return val ?? "";
}

export default async function HomePage({ searchParams }: HomePageProps) {
  const sp = await searchParams;
  const q = firstParam(sp.q);
  const rawMode = firstParam(sp.mode);
  const mode: SearchMode =
    rawMode === "keyword" || rawMode === "semantic" ? rawMode : "hybrid";
  const fuzzy = firstParam(sp.fuzzy) !== "false";
  const sourceId = firstParam(sp.source_id);
  const kind = firstParam(sp.kind);
  const ext = firstParam(sp.ext);

  const conn = await getCompanionConnection();

  let session: PortalSession;
  let status: SystemStatus | null = null;
  let sources: SourceInfo[] = [];
  let documents: DocumentRecord[] = [];
  let hits: SearchHit[] = [];

  if (conn.mode === "demo") {
    session = { mode: "demo", companionUrl: conn.url, connected: true };
    status = getDemoStatus();
    sources = DEMO_SOURCES;
    if (q.trim()) {
      hits = searchDemoDocuments({
        q,
        mode,
        fuzzy,
        source_id: sourceId || null,
        kind: kind || null,
        ext: ext || null,
      });
    } else {
      documents = filterDemoDocuments({
        source_id: sourceId || null,
        kind: kind || null,
        ext: ext || null,
      });
    }
  } else {
    const [statusRes, sourcesRes, dataRes] = await Promise.all([
      fetchCompanionJson<SystemStatus>(conn, "/api/status"),
      fetchCompanionJson<SourceInfo[]>(conn, "/api/sources"),
      q.trim()
        ? fetchCompanionJson<SearchHit[]>(conn, "/api/search", {
            q,
            mode,
            fuzzy: String(fuzzy),
            source_id: sourceId || undefined,
            kind: kind || undefined,
            ext: ext || undefined,
          })
        : fetchCompanionJson<DocumentRecord[]>(conn, "/api/documents", {
            source_id: sourceId || undefined,
            kind: kind || undefined,
            ext: ext || undefined,
          }),
    ]);

    if (statusRes.ok) {
      session = { mode: "live", companionUrl: conn.url, connected: true };
      status = statusRes.data;
      sources = sourcesRes.ok ? sourcesRes.data : [];
      if (dataRes.ok) {
        if (q.trim()) {
          hits = dataRes.data as SearchHit[];
        } else {
          documents = dataRes.data as DocumentRecord[];
        }
      }
    } else {
      session = {
        mode: "live",
        companionUrl: conn.url,
        connected: false,
        error: statusRes.error,
      };
    }
  }

  return (
    <PortalWorkspace
      initialSession={session}
      initialStatus={status}
      initialSources={sources}
      initialDocuments={documents}
      initialHits={hits}
      initialFilters={{ q, mode, fuzzy, sourceId, kind, ext }}
    />
  );
}
