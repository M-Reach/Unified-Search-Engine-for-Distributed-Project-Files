import { invoke } from "@tauri-apps/api/core";
import type {
  CompanionStatus,
  DocumentPreview,
  DocumentRecord,
  FolderRecord,
  SearchHit,
  SearchQuery,
  SourceInfo,
  SourceKind,
  SyncResultDto,
  SystemStatus,
} from "./types";

export const api = {
  getSystemStatus: () => invoke<SystemStatus>("get_system_status"),
  listSources: () => invoke<SourceInfo[]>("list_sources"),
  listFolders: (sourceId: string | null) =>
    invoke<FolderRecord[]>("list_folders", { sourceId }),
  listDocuments: (params: {
    sourceId: string | null;
    sourceKind: SourceKind | null;
    folderId: string | null;
    extension: string | null;
    searchText: string | null;
    limit: number;
    offset?: number;
  }) => invoke<DocumentRecord[]>("list_documents", params),
  searchDocuments: (query: SearchQuery) =>
    invoke<SearchHit[]>("search_documents", { query }),
  openDocument: (docId: string) => invoke<void>("open_document", { docId }),
  getDocumentPreview: (docId: string) =>
    invoke<DocumentPreview>("get_document_preview", { docId }),
  retryFailedExtractions: () => invoke<number>("retry_failed_extractions"),

  addLocalSource: (rootPath: string, name: string | null = null) =>
    invoke<SourceInfo>("add_local_source", { name, rootPath }),
  syncSource: (sourceId: string) =>
    invoke<SyncResultDto>("sync_source", { sourceId }),
  removeSource: (sourceId: string) =>
    invoke<void>("remove_source", { sourceId }),

  connectBoxOAuth: (params: {
    clientId: string;
    clientSecret: string;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_box_oauth", params),
  connectBoxToken: (params: {
    accessToken: string;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_box_token", params),

  connectGdriveOAuth: (params: {
    clientId: string;
    clientSecret: string;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_gdrive_oauth", params),
  connectGdriveToken: (params: {
    accessToken: string;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_gdrive_token", params),

  connectOnedriveOAuth: (params: {
    clientId: string;
    clientSecret: string;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_onedrive_oauth", params),
  connectOnedriveToken: (params: {
    accessToken: string;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_onedrive_token", params),

  connectImapSource: (params: {
    host: string;
    port: number;
    username: string;
    password: string;
    mailbox: string;
    maxMessages: number;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_imap_source", params),

  connectSftpSource: (params: {
    host: string;
    port: number;
    username: string;
    password: string;
    remotePath: string;
    sourceName: string | null;
  }) => invoke<SourceInfo>("connect_sftp_source", params),

  getCompanionStatus: () => invoke<CompanionStatus>("get_companion_status"),
  startCompanion: () => invoke<CompanionStatus>("start_companion"),
  stopCompanion: () => invoke<CompanionStatus>("stop_companion"),
};
