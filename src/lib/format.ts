import type { SourceKind } from "./types";

export type DateFilter = "any" | "7d" | "30d" | "year";

export const QUICK_EXTENSIONS = ["pdf", "docx", "xlsx", "txt", "md"] as const;

export function formatBytes(bytes: number): string {
  if (bytes === 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  return `${(bytes / Math.pow(1024, i)).toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

export function formatDate(iso: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  return Number.isNaN(d.getTime())
    ? iso
    : d.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

export function computeModifiedAfter(filter: DateFilter): string | null {
  const now = new Date();
  if (filter === "7d") {
    return new Date(now.getTime() - 7 * 86400 * 1000).toISOString();
  }
  if (filter === "30d") {
    return new Date(now.getTime() - 30 * 86400 * 1000).toISOString();
  }
  if (filter === "year") {
    return new Date(Date.UTC(now.getUTCFullYear(), 0, 1)).toISOString();
  }
  return null;
}

export function sourceKindLabel(kind: SourceKind): string {
  switch (kind) {
    case "box":
      return "Box Cloud";
    case "google_drive":
      return "Google Drive";
    case "onedrive":
      return "OneDrive";
    case "imap":
      return "Email (IMAP)";
    case "sftp":
      return "NAS / SFTP";
    default:
      return "Local";
  }
}
