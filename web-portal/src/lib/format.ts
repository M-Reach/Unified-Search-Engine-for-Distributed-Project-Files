import type { SourceKind } from "./types";

export const SOURCE_KIND_META: Record<
  SourceKind,
  { label: string; short: string; badgeClass: string }
> = {
  local_fs: {
    label: "Local Filesystem",
    short: "Local",
    badgeClass: "bg-slate-800 text-slate-200 border-slate-700",
  },
  box: {
    label: "Box Cloud",
    short: "Box",
    badgeClass: "bg-blue-950/80 text-blue-300 border-blue-800/70",
  },
  google_drive: {
    label: "Google Drive",
    short: "GDrive",
    badgeClass: "bg-emerald-950/80 text-emerald-300 border-emerald-800/70",
  },
  onedrive: {
    label: "OneDrive",
    short: "OneDrive",
    badgeClass: "bg-sky-950/80 text-sky-300 border-sky-800/70",
  },
  imap: {
    label: "Email (IMAP)",
    short: "IMAP",
    badgeClass: "bg-amber-950/80 text-amber-300 border-amber-800/70",
  },
  sftp: {
    label: "NAS / SFTP",
    short: "SFTP",
    badgeClass: "bg-purple-950/80 text-purple-300 border-purple-800/70",
  },
};

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let val = bytes / 1024;
  let i = 0;
  while (val >= 1024 && i < units.length - 1) {
    val /= 1024;
    i++;
  }
  return `${val.toFixed(val >= 10 ? 1 : 2)} ${units[i]}`;
}

export function formatDate(iso: string | null): string {
  if (!iso) return "—";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return new Intl.DateTimeFormat("en-GB", {
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(d);
}
