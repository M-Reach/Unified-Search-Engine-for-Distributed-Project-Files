import { NextResponse } from "next/server";
import { fetchCompanionJson, getCompanionConnection } from "@/lib/companion";
import { getDemoStatus } from "@/lib/demo-data";
import type { SystemStatus } from "@/lib/types";

export async function GET() {
  const conn = await getCompanionConnection();
  if (conn.mode === "demo") {
    return NextResponse.json(getDemoStatus());
  }

  const result = await fetchCompanionJson<SystemStatus>(conn, "/api/status");
  if (!result.ok) {
    return NextResponse.json({ error: result.error }, { status: result.status });
  }
  return NextResponse.json(result.data);
}
