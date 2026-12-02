import { cookies } from "next/headers";

export const COOKIE_COMPANION_URL = "use_portal_companion_url";
export const COOKIE_COMPANION_TOKEN = "use_portal_companion_token";
export const COOKIE_PORTAL_MODE = "use_portal_mode";

export interface CompanionConnection {
  mode: "live" | "demo";
  url: string | null;
  token: string | null;
}

export async function getCompanionConnection(): Promise<CompanionConnection> {
  const store = await cookies();
  const modeCookie = store.get(COOKIE_PORTAL_MODE)?.value;
  const cookieUrl = store.get(COOKIE_COMPANION_URL)?.value?.trim() || null;
  const cookieToken = store.get(COOKIE_COMPANION_TOKEN)?.value?.trim() || null;

  const envUrl = process.env.COMPANION_URL?.trim() || null;
  const envToken = process.env.COMPANION_TOKEN?.trim() || null;

  const url = cookieUrl || envUrl;
  const token = cookieToken || envToken;

  if (modeCookie === "demo") {
    return { mode: "demo", url, token };
  }
  if (url && token) {
    return { mode: "live", url: url.replace(/\/+$/, ""), token };
  }
  return { mode: "demo", url: null, token: null };
}

export async function fetchCompanionJson<T>(
  conn: CompanionConnection,
  path: string,
  searchParams?: Record<string, string | undefined | null>,
): Promise<{ ok: true; data: T } | { ok: false; status: number; error: string }> {
  if (!conn.url || !conn.token) {
    return { ok: false, status: 400, error: "Companion server not configured" };
  }

  const target = new URL(path, `${conn.url}/`);
  if (searchParams) {
    for (const [k, v] of Object.entries(searchParams)) {
      if (v !== undefined && v !== null && v !== "") {
        target.searchParams.set(k, v);
      }
    }
  }

  try {
    const res = await fetch(target.toString(), {
      method: "GET",
      headers: {
        Authorization: `Bearer ${conn.token}`,
        Accept: "application/json",
      },
      cache: "no-store",
      signal: AbortSignal.timeout(5000),
    });

    if (!res.ok) {
      const text = await res.text().catch(() => res.statusText);
      return {
        ok: false,
        status: res.status,
        error:
          res.status === 401
            ? "Invalid or expired Companion pairing token."
            : text || `Companion responded with HTTP ${res.status}`,
      };
    }

    const data = (await res.json()) as T;
    return { ok: true, data };
  } catch (err) {
    const message =
      err instanceof Error ? err.message : "Failed to reach Companion server";
    return {
      ok: false,
      status: 502,
      error: `Cannot reach Rust Companion server at ${conn.url}: ${message}`,
    };
  }
}
