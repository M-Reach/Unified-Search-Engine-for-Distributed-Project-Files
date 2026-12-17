export type SourceKind = "local_fs" | "box" | "google_drive" | "onedrive" | "imap" | "sftp";

export interface SourceInfo {
  id: string;
  name: string;
  kind: SourceKind;
  root_path: string;
  enabled: boolean;
  last_synced_at: string | null;
}

export interface FolderRecord {
  id: string;
  source_id: string;
  parent_id: string | null;
  external_id: string | null;
  name: string;
  path: string;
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

export interface SearchFilters {
  source_ids: string[];
  source_kinds: SourceKind[];
  extensions: string[];
  modified_after: string | null;
  modified_before: string | null;
}

export type SearchMode = "keyword" | "semantic" | "hybrid";

export interface SearchQuery {
  text: string;
  filters: SearchFilters;
  fuzzy: boolean;
  mode: SearchMode;
  limit: number;
  offset: number;
}

export interface SearchHit {
  document: DocumentRecord;
  score: number;
  snippet: string | null;
}

export interface SyncResultDto {
  source_id: string;
  folders_synced: number;
  documents_added: number;
  documents_updated: number;
  documents_unchanged: number;
  documents_removed: number;
}

export interface SystemStatus {
  sources_count: number;
  documents_count: number;
  indexed_count: number;
  pending_count: number;
  failed_count: number;
  app_data_dir: string;
}

export interface CompanionStatus {
  running: boolean;
  url: string | null;
  token: string | null;
  qr_svg: string | null;
}

export type DocumentPreview =
  | { kind: "image"; mime_type: string; data_base64: string }
  | { kind: "pdf"; data_base64: string }
  | { kind: "text"; content: string; format: string; truncated: boolean }
  | { kind: "unsupported"; reason: string };
