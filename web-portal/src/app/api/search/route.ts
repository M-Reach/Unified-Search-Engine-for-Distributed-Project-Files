import { NextRequest, NextResponse } from "next/server";
import { fetchCompanionJson, getCompanionConnection } from "@/lib/companion";
import { searchDemoDocuments } from "@/lib/demo-data";
import type { SearchHit, SearchMode } from "@/lib/types";

export async function GET(req: NextRequest) {
  const sp = req.nextUrl.searchParams;
  const q = sp.get("q") ?? "";
  const rawMode = sp.get("mode");
  const mode: SearchMode =
    rawMode === "keyword" || rawMode === "semantic" ? rawMode : "hybrid";
  const fuzzy = sp.get("fuzzy") !== "false";
  const ext = sp.get("ext");
  const kind = sp.get("kind");
  const source_id = sp.get("source_id");

  const conn = await getCompanionConnection();
  if (conn.mode === "demo") {
    return NextResponse.json(
      searchDemoDocuments({ q, mode, fuzzy, ext, kind, source_id }),
    );
  }

  const result = await fetchCompanionJson<SearchHit[]>(conn, "/api/search", {
    q,
    mode,
    fuzzy: String(fuzzy),
    ext,
    kind,
    source_id,
  });
  if (!result.ok) {
    return NextResponse.json({ error: result.error }, { status: result.status });
  }
  return NextResponse.json(result.data);
}
