import { NextResponse } from "next/server";
import { fetchCompanionJson, getCompanionConnection } from "@/lib/companion";
import { DEMO_SOURCES } from "@/lib/demo-data";
import type { SourceInfo } from "@/lib/types";

export async function GET() {
  const conn = await getCompanionConnection();
  if (conn.mode === "demo") {
    return NextResponse.json(DEMO_SOURCES);
  }

  const result = await fetchCompanionJson<SourceInfo[]>(conn, "/api/sources");
  if (!result.ok) {
    return NextResponse.json({ error: result.error }, { status: result.status });
  }
  return NextResponse.json(result.data);
}
