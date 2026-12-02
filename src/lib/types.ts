export type SourceKind = "local_fs" | "box" | "imap" | "sftp";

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
  name: string;
  path: string;
  extension: string | null;
  mime_type: string | null;
  size_bytes: number;
  modified_at: string | null;
  index_status: "pending" | "indexed" | "failed" | "skipped";
}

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
