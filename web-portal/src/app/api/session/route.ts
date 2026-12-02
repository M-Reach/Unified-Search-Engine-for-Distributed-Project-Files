import { NextRequest, NextResponse } from "next/server";
import {
  COOKIE_COMPANION_TOKEN,
  COOKIE_COMPANION_URL,
  COOKIE_PORTAL_MODE,
  fetchCompanionJson,
  getCompanionConnection,
} from "@/lib/companion";
import type { PortalSession, SystemStatus } from "@/lib/types";

export async function GET() {
  const conn = await getCompanionConnection();
  if (conn.mode === "demo") {
    const payload: PortalSession = {
      mode: "demo",
      companionUrl: conn.url,
      connected: true,
    };
    return NextResponse.json(payload);
  }

  const check = await fetchCompanionJson<SystemStatus>(conn, "/api/status");
  const payload: PortalSession = {
    mode: "live",
    companionUrl: conn.url,
    connected: check.ok,
    error: check.ok ? null : check.error,
  };
  return NextResponse.json(payload);
}

export async function POST(req: NextRequest) {
  const body = (await req.json().catch(() => ({}))) as {
    mode?: "live" | "demo";
    companionUrl?: string;
    token?: string;
  };

  if (body.mode === "demo") {
    const res = NextResponse.json<PortalSession>({
      mode: "demo",
      companionUrl: null,
      connected: true,
    });
    res.cookies.set(COOKIE_PORTAL_MODE, "demo", {
      httpOnly: true,
      sameSite: "lax",
      path: "/",
    });
    return res;
  }

  let rawUrl = (body.companionUrl ?? "").trim();
  let token = (body.token ?? "").trim();

  if (!rawUrl) {
    return NextResponse.json(
      { error: "Companion URL is required (e.g. http://127.0.0.1:42820)." },
      { status: 400 },
    );
  }

  // Allow pasting the full QR pairing URL (http://192.168.x.x:42820/?token=...)
  let parsedUrl: URL;
  try {
    parsedUrl = new URL(
      rawUrl.startsWith("http://") || rawUrl.startsWith("https://")
        ? rawUrl
        : `http://${rawUrl}`,
    );
  } catch {
    return NextResponse.json(
      { error: "Invalid Companion URL format." },
      { status: 400 },
    );
  }

  if (!token) {
    const urlToken = parsedUrl.searchParams.get("token");
    if (urlToken) token = urlToken.trim();
  }

  if (!token) {
    return NextResponse.json(
      { error: "Pairing token is required." },
      { status: 400 },
    );
  }

  const baseUrl = `${parsedUrl.protocol}//${parsedUrl.host}`;
  const verify = await fetchCompanionJson<SystemStatus>(
    { mode: "live", url: baseUrl, token },
    "/api/status",
  );

  if (!verify.ok) {
    return NextResponse.json(
      { error: verify.error },
      { status: verify.status === 401 ? 401 : 502 },
    );
  }

  const res = NextResponse.json<PortalSession>({
    mode: "live",
    companionUrl: baseUrl,
    connected: true,
  });

  const cookieOpts = {
    httpOnly: true,
    sameSite: "lax" as const,
    path: "/",
    maxAge: 60 * 60 * 24 * 7,
  };

  res.cookies.set(COOKIE_PORTAL_MODE, "live", cookieOpts);
  res.cookies.set(COOKIE_COMPANION_URL, baseUrl, cookieOpts);
  res.cookies.set(COOKIE_COMPANION_TOKEN, token, cookieOpts);
  return res;
}

export async function DELETE() {
  const res = NextResponse.json<PortalSession>({
    mode: "demo",
    companionUrl: null,
    connected: true,
  });
  res.cookies.delete(COOKIE_COMPANION_URL);
  res.cookies.delete(COOKIE_COMPANION_TOKEN);
  res.cookies.set(COOKIE_PORTAL_MODE, "demo", {
    httpOnly: true,
    sameSite: "lax",
    path: "/",
  });
  return res;
}
