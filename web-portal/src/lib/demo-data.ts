import type {
  DocumentRecord,
  SearchHit,
  SearchMode,
  SourceInfo,
  SourceKind,
  SystemStatus,
} from "./types";

export const DEMO_SOURCES: SourceInfo[] = [
  {
    id: "src-local-tum",
    name: "TUM_Campus_BIM_Archive",
    kind: "local_fs",
    root_path: "E:\\Projects\\TUM_Campus_Expansion_2026",
    enabled: true,
    last_synced_at: "2026-12-02T22:14:00Z",
  },
  {
    id: "src-box-struct",
    name: "Box — Structural Engineering",
    kind: "box",
    root_path: "box://folder/284910324/Structural_Deliverables",
    enabled: true,
    last_synced_at: "2026-12-02T22:10:00Z",
  },
  {
    id: "src-gdrive-mep",
    name: "Google Drive — MEP Coordination",
    kind: "google_drive",
    root_path: "gdrive://1A9xK2_MEP_Shared_Drive",
    enabled: true,
    last_synced_at: "2026-12-02T21:58:00Z",
  },
  {
    id: "src-onedrive-pm",
    name: "OneDrive — Project Controls",
    kind: "onedrive",
    root_path: "onedrive://drive/CCBE_Project_Controls",
    enabled: true,
    last_synced_at: "2026-12-02T21:45:00Z",
  },
  {
    id: "src-imap-rfi",
    name: "IMAP — RFI & Submittals Inbox",
    kind: "imap",
    root_path: "imap://mail.ccbe-project.tum.de/INBOX/RFIs",
    enabled: true,
    last_synced_at: "2026-12-02T22:05:00Z",
  },
  {
    id: "src-sftp-nas",
    name: "Synology NAS — LiDAR & Specs",
    kind: "sftp",
    root_path: "sftp://nas.studio.local:22/volume1/AEC_Deliverables",
    enabled: true,
    last_synced_at: "2026-12-02T20:30:00Z",
  },
];

export const DEMO_DOCUMENTS: DocumentRecord[] = [
  {
    id: "doc-ifc-001",
    source_id: "src-local-tum",
    source_kind: "local_fs",
    folder_id: "fld-bim",
    external_id: null,
    name: "TUM_LabBuilding_STR_v4.2.ifc",
    path: "E:\\Projects\\TUM_Campus_Expansion_2026\\02_BIM\\Structural\\TUM_LabBuilding_STR_v4.2.ifc",
    extension: "ifc",
    mime_type: "application/x-step",
    size_bytes: 48_920_440,
    created_at: "2026-11-18T09:12:00Z",
    modified_at: "2026-12-01T16:40:00Z",
    content_hash: "sha256:9f82a1e4",
    text_preview:
      "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView_V2.0]'),'2;1');\nFILE_NAME('TUM_LabBuilding_STR_v4.2.ifc','2026-12-01T16:38:00',('Structural Team'),('CCBE TUM'),'IFC4X3_ADD2','','');\nENDSEC;\nDATA;\n#10=IFCPROJECT('2O2Fr$t4X7Zf8NOew3FLOH',#5,'TUM Civil Engineering Lab Wing',$,$,$,$,(#20),#25);\n#112=IFCCOLUMN('1aBcDeFgHiJkLmNoPqRsTu',#5,'C30/37 Reinforced Concrete Column Grid B4',$,'Column-450x450',#110,#115,'STR-COL-B4',.COLUMN.);\n#204=IFCSLAB('3xYzAbCdEfGhIjKlMnOpQr',#5,'Post-Tensioned Floor Slab Level 02 - Fire Rating REI 90',$,'Slab-320mm',#200,#205,'STR-SLB-L02',.FLOOR.);",
    index_status: "indexed",
    error_message: null,
  },
  {
    id: "doc-ids-002",
    source_id: "src-box-struct",
    source_kind: "box",
    folder_id: "fld-ids",
    external_id: "box-file-8891201",
    name: "FireSafety_LoadBearing_Validation.ids",
    path: "Box / Structural_Deliverables / QA_Rules / FireSafety_LoadBearing_Validation.ids",
    extension: "ids",
    mime_type: "application/xml",
    size_bytes: 28_412,
    created_at: "2026-11-20T11:00:00Z",
    modified_at: "2026-12-02T10:22:00Z",
    content_hash: "sha256:4c21d8b9",
    text_preview:
      "<ids xmlns=\"http://standards.buildingsmart.org/IDS\">\n  <info>\n    <title>TUM Fire Safety & Load-Bearing IDS 1.0 Specification</title>\n    <author>qa@ccbe.tum.de</author>\n  </info>\n  <specifications>\n    <specification name=\"Load-Bearing Walls Fire Rating\" ifcVersion=\"IFC4\">\n      <applicability>\n        <entity><name><simpleValue>IFCWALL</simpleValue></name></entity>\n        <property dataType=\"IFCBOOLEAN\"><propertySet><simpleValue>Pset_WallCommon</simpleValue></propertySet><baseName><simpleValue>LoadBearing</simpleValue></baseName><value><simpleValue>TRUE</simpleValue></value></property>\n      </applicability>\n      <requirements>\n        <property dataType=\"IFCLABEL\"><propertySet><simpleValue>Pset_WallCommon</simpleValue></propertySet><baseName><simpleValue>FireRating</simpleValue></baseName><value><xs:restriction><xs:pattern value=\"REI (60|90|120)\"/></xs:restriction></value></property>\n      </requirements>\n    </specification>\n  </specifications>\n</ids>",
    index_status: "indexed",
    error_message: null,
  },
  {
    id: "doc-pdf-003",
    source_id: "src-box-struct",
    source_kind: "box",
    folder_id: "fld-reports",
    external_id: "box-file-8891554",
    name: "Geotechnical_Foundation_Report_RevC.pdf",
    path: "Box / Structural_Deliverables / Reports / Geotechnical_Foundation_Report_RevC.pdf",
    extension: "pdf",
    mime_type: "application/pdf",
    size_bytes: 6_420_190,
    created_at: "2026-10-14T14:30:00Z",
    modified_at: "2026-11-29T18:15:00Z",
    content_hash: "sha256:7e19c4a1",
    text_preview:
      "GEOTECHNICAL INVESTIGATION REPORT — REVISION C\nProject: TUM Campus Expansion Lab Wing (Munich Garching)\n\nExecutive Summary:\nSubsurface boreholes BH-01 through BH-08 encountered dense quaternary Munich gravel (Quartärer Kies) at 1.8 m below grade with groundwater table measured at -4.6 m. Recommended allowable bearing capacity for pad footings is 380 kN/m² with differential settlement < 12 mm. Deep bored piles (Ø 900 mm) are recommended under the heavy testing hall crane columns along Grid A–C.",
    index_status: "indexed",
    error_message: null,
  },
  {
    id: "doc-xlsx-004",
    source_id: "src-onedrive-pm",
    source_kind: "onedrive",
    folder_id: "fld-boq",
    external_id: "od-item-4412a",
    name: "BOQ_Concrete_Steel_Quantities_Q4.xlsx",
    path: "OneDrive / CCBE_Project_Controls / Cost_Estimation / BOQ_Concrete_Steel_Quantities_Q4.xlsx",
    extension: "xlsx",
    mime_type:
      "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    size_bytes: 1_284_992,
    created_at: "2026-11-05T08:45:00Z",
    modified_at: "2026-12-02T14:05:00Z",
    content_hash: "sha256:1b94f0e2",
    text_preview:
      "Sheet: Structural_Takeoff\nWBS | Element Type | Concrete Grade | Volume (m3) | Rebar (t) | Unit Rate (EUR) | Total (EUR)\n2.1.1 | Bored Piles Ø900 | C30/37 | 412.5 | 51.4 | 420.00 | 173,250\n2.1.2 | Raft Foundation | C35/45 | 890.0 | 112.0 | 310.00 | 275,900\n2.2.1 | Columns Grid A-D | C30/37 | 215.4 | 38.2 | 485.00 | 104,469\n2.2.2 | Post-Tensioned Slabs L01-L03 | C35/45 | 1,420.0 | 164.5 | 395.00 | 560,900\nNotes: Verified against IFC4X3 export v4.2; includes 5% waste factor.",
    index_status: "indexed",
    error_message: null,
  },
  {
    id: "doc-pdf-005",
    source_id: "src-gdrive-mep",
    source_kind: "google_drive",
    folder_id: "fld-hvac",
    external_id: "gd-file-99210ab",
    name: "HVAC_Clash_Resolution_Log_Level02.pdf",
    path: "Google Drive / MEP_Shared_Drive / Clash_Reports / HVAC_Clash_Resolution_Log_Level02.pdf",
    extension: "pdf",
    mime_type: "application/pdf",
    size_bytes: 3_190_811,
    created_at: "2026-11-26T15:10:00Z",
    modified_at: "2026-12-02T09:50:00Z",
    content_hash: "sha256:6d31e5f7",
    text_preview:
      "BIM COORDINATION — CLASH RESOLUTION LOG (LEVEL 02)\nClash #1042 [HARD CLASH - RESOLVED]: Supply air duct 800x400 mm intersecting structural drop beam STR-BM-B4 at elevation +6.45 m. Resolution: Re-routed duct south by 650 mm and added fire damper FD-204 (EI 90).\nClash #1049 [SOFT CLASH - OPEN]: Cable tray CT-09 clearance below chilled water pipe < 150 mm near Lab Room 214.",
    index_status: "indexed",
    error_message: null,
  },
  {
    id: "doc-eml-006",
    source_id: "src-imap-rfi",
    source_kind: "imap",
    folder_id: "fld-rfi",
    external_id: "imap-uid-7821",
    name: "RFI-087_Rebar_Coupler_Approval_Grid_B4.eml",
    path: "IMAP / INBOX / RFIs / RFI-087_Rebar_Coupler_Approval_Grid_B4.eml",
    extension: "eml",
    mime_type: "message/rfc822",
    size_bytes: 412_300,
    created_at: "2026-12-01T13:20:00Z",
    modified_at: "2026-12-01T13:20:00Z",
    content_hash: "sha256:a109c3d4",
    text_preview:
      "From: site.engineer@bau-muenchen.de\nTo: structural.lead@ccbe.tum.de\nSubject: RFI-087: Mechanical Rebar Coupler Approval at Column Grid B4\n\nHi Team,\nDue to high reinforcement congestion at the beam-column joint on Grid B4 (Level 02), we request approval to substitute lap splices on Ø28 B500B bars with ETA-certified threaded mechanical couplers. Attached is the manufacturer test certificate and updated shop drawing markup.\n\nBest regards,\nLukas Weber — Site Supervision",
    index_status: "indexed",
    error_message: null,
  },
  {
    id: "doc-docx-007",
    source_id: "src-onedrive-pm",
    source_kind: "onedrive",
    folder_id: "fld-minutes",
    external_id: "od-item-7782c",
    name: "Weekly_BIM_Coordination_Minutes_W48.docx",
    path: "OneDrive / CCBE_Project_Controls / Meeting_Minutes / Weekly_BIM_Coordination_Minutes_W48.docx",
    extension: "docx",
    mime_type:
      "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    size_bytes: 184_320,
    created_at: "2026-11-28T17:00:00Z",
    modified_at: "2026-11-29T08:12:00Z",
    content_hash: "sha256:8f41b2c0",
    text_preview:
      "WEEKLY BIM COORDINATION MEETING — WEEK 48\nAttendees: Architecture, Structural, MEP, Project Controls\n\nAction Items:\n1. Structural team to publish IFC4X3 v4.2 with updated FireRating Pset_WallCommon properties before Friday.\n2. MEP team to resolve Clash #1049 in Lab Room 214 and upload updated Navisworks / BCF issues to Google Drive.\n3. QA to run automated IDS validation (FireSafety_LoadBearing_Validation.ids) on federated model.",
    index_status: "indexed",
    error_message: null,
  },
  {
    id: "doc-md-008",
    source_id: "src-sftp-nas",
    source_kind: "sftp",
    folder_id: "fld-specs",
    external_id: "/volume1/AEC_Deliverables/BIM_Execution_Plan.md",
    name: "BIM_Execution_Plan_ISO19650.md",
    path: "SFTP / volume1 / AEC_Deliverables / Standards / BIM_Execution_Plan_ISO19650.md",
    extension: "md",
    mime_type: "text/markdown",
    size_bytes: 19_480,
    created_at: "2026-09-10T10:00:00Z",
    modified_at: "2026-11-15T12:30:00Z",
    content_hash: "sha256:2e77a9d1",
    text_preview:
      "# BIM Execution Plan (BEP) — ISO 19650-2\n\n## 1. Common Data Environment (CDE)\nProject files are distributed across Local Workstations, Box Cloud (Structural), Google Drive (MEP), OneDrive (Project Controls), and Synology NAS (LiDAR & Standards). The Unified Search Engine indexes all sources into a single searchable virtual namespace.\n\n## 2. Naming Convention\n`<Project>-<Originator>-<Zone>-<Level>-<Type>-<Role>-<Number>`\nExample: `TUM-STR-Z1-L02-M3-S-0004.ifc`",
    index_status: "indexed",
    error_message: null,
  },
];

export function getDemoStatus(): SystemStatus {
  const indexed = DEMO_DOCUMENTS.filter(
    (d) => d.index_status === "indexed",
  ).length;
  return {
    sources_count: DEMO_SOURCES.length,
    documents_count: DEMO_DOCUMENTS.length,
    indexed_count: indexed,
    app_data_dir: "Demo Sandbox (connect Tauri Companion for live local index)",
  };
}

export function filterDemoDocuments(opts: {
  source_id?: string | null;
  kind?: string | null;
  ext?: string | null;
}): DocumentRecord[] {
  return DEMO_DOCUMENTS.filter((doc) => {
    if (opts.source_id && doc.source_id !== opts.source_id) return false;
    if (opts.kind && opts.kind !== "all" && doc.source_kind !== opts.kind)
      return false;
    if (
      opts.ext &&
      (doc.extension ?? "").toLowerCase() !== opts.ext.toLowerCase()
    ) {
      return false;
    }
    return true;
  });
}

function buildSnippet(text: string, terms: string[]): string {
  const lower = text.toLowerCase();
  let bestIdx = 0;
  for (const term of terms) {
    const idx = lower.indexOf(term);
    if (idx >= 0) {
      bestIdx = Math.max(0, idx - 48);
      break;
    }
  }
  const slice = text.slice(bestIdx, bestIdx + 220).replace(/\s+/g, " ").trim();
  return bestIdx > 0 ? `…${slice}…` : `${slice}${text.length > 220 ? "…" : ""}`;
}

export function searchDemoDocuments(opts: {
  q: string;
  mode: SearchMode;
  fuzzy: boolean;
  source_id?: string | null;
  kind?: string | null;
  ext?: string | null;
}): SearchHit[] {
  const query = opts.q.trim().toLowerCase();
  if (!query) return [];

  const terms = query.split(/\s+/).filter(Boolean);
  const candidates = filterDemoDocuments(opts);

  // Lightweight semantic synonyms for demo mode
  const semanticExpansions: Record<string, string[]> = {
    fire: ["rei", "rating", "damper", "safety", "ids"],
    concrete: ["c30/37", "c35/45", "slab", "column", "rebar", "foundation"],
    clash: ["hvac", "duct", "beam", "coordination", "mep", "bcf"],
    soil: ["geotechnical", "gravel", "borehole", "groundwater", "pile"],
    cost: ["boq", "eur", "quantity", "takeoff", "rate"],
    bim: ["ifc", "ids", "iso 19650", "cde", "federated"],
  };

  const expandedTerms = new Set(terms);
  if (opts.mode === "semantic" || opts.mode === "hybrid") {
    for (const term of terms) {
      for (const [key, syns] of Object.entries(semanticExpansions)) {
        if (term.includes(key) || syns.some((s) => term.includes(s))) {
          expandedTerms.add(key);
          syns.forEach((s) => expandedTerms.add(s));
        }
      }
    }
  }

  const hits: SearchHit[] = [];
  for (const doc of candidates) {
    const nameLower = doc.name.toLowerCase();
    const pathLower = doc.path.toLowerCase();
    const bodyLower = (doc.text_preview ?? "").toLowerCase();
    let score = 0;

    for (const term of terms) {
      if (nameLower.includes(term)) score += 6.0;
      if (pathLower.includes(term)) score += 3.0;
      if (bodyLower.includes(term)) score += 2.0;

      // Simple fuzzy prefix match for typos when fuzzy=true
      if (opts.fuzzy && term.length >= 4 && score === 0) {
        const prefix = term.slice(0, term.length - 1);
        if (
          nameLower.includes(prefix) ||
          pathLower.includes(prefix) ||
          bodyLower.includes(prefix)
        ) {
          score += 1.25;
        }
      }
    }

    if (opts.mode === "semantic" || opts.mode === "hybrid") {
      for (const syn of expandedTerms) {
        if (terms.includes(syn)) continue;
        if (bodyLower.includes(syn) || nameLower.includes(syn)) {
          score += opts.mode === "semantic" ? 1.8 : 0.9;
        }
      }
    }

    if (score > 0) {
      hits.push({
        document: doc,
        score: Number(score.toFixed(2)),
        snippet: doc.text_preview
          ? buildSnippet(doc.text_preview, Array.from(expandedTerms))
          : null,
      });
    }
  }

  return hits.sort((a, b) => b.score - a.score);
}

export function getDemoDocumentById(id: string): DocumentRecord | null {
  return DEMO_DOCUMENTS.find((d) => d.id === id) ?? null;
}
