import { NextRequest, NextResponse } from "next/server";
import { fetchCompanionJson, getCompanionConnection } from "@/lib/companion";
import { filterDemoDocuments } from "@/lib/demo-data";
import type { DocumentRecord } from "@/lib/types";

export async function GET(req: NextRequest) {
  const sp = req.nextUrl.searchParams;
  const source_id = sp.get("source_id");
  const kind = sp.get("kind");
  const ext = sp.get("ext");

  const conn = await getCompanionConnection();
  if (conn.mode === "demo") {
    return NextResponse.json(filterDemoDocuments({ source_id, kind, ext }));
  }

  const result = await fetchCompanionJson<DocumentRecord[]>(
    conn,
    "/api/documents",
    { source_id, kind, ext },
  );
  if (!result.ok) {
    return NextResponse.json({ error: result.error }, { status: result.status });
  }
  return NextResponse.json(result.data);
}
