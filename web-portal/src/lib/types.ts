export type SourceKind =
  | "local_fs"
  | "box"
  | "google_drive"
  | "onedrive"
  | "imap"
  | "sftp";

export interface SourceInfo {
  id: string;
  name: string;
  kind: SourceKind;
  root_path: string;
  enabled: boolean;
  last_synced_at: string | null;
}

export interface DocumentRecord {
  id: string;
  source_id: string;
  source_kind: SourceKind;
  folder_id: string | null;
  external_id: string | null;
  name: string;
  path: string;
  extension: string | null;
  mime_type: string | null;
  size_bytes: number;
  created_at: string | null;
  modified_at: string | null;
  content_hash: string | null;
  text_preview: string | null;
  index_status: "pending" | "indexed" | "failed" | "skipped";
  error_message: string | null;
}

export type SearchMode = "keyword" | "semantic" | "hybrid";

export interface SearchHit {
  document: DocumentRecord;
  score: number;
  snippet: string | null;
}

export interface SystemStatus {
  sources_count: number;
  documents_count: number;
  indexed_count: number;
  app_data_dir: string;
}

export interface PortalSession {
  mode: "live" | "demo";
  companionUrl: string | null;
  connected: boolean;
  error?: string | null;
}
