import { describe, it, expect } from "vitest";
import {
  computeModifiedAfter,
  formatBytes,
  formatDate,
  sourceKindLabel,
} from "./format";

describe("formatBytes", () => {
  it("formats zero and byte-scale values", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
  });

  it("formats KB, MB, and GB values", () => {
    expect(formatBytes(1024)).toBe("1.0 KB");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(1024 * 1024 * 2.5)).toBe("2.5 MB");
    expect(formatBytes(1024 ** 3)).toBe("1.0 GB");
  });
});

describe("formatDate", () => {
  it("returns em dash for null", () => {
    expect(formatDate(null)).toBe("—");
  });

  it("returns raw string for invalid dates", () => {
    expect(formatDate("not-a-date")).toBe("not-a-date");
  });

  it("formats valid ISO dates", () => {
    const formatted = formatDate("2026-03-15T12:00:00Z");
    expect(formatted).toContain("2026");
  });
});

describe("computeModifiedAfter", () => {
  it("returns null for 'any'", () => {
    expect(computeModifiedAfter("any")).toBeNull();
  });

  it("returns an earlier ISO timestamp for 7d, 30d, and year", () => {
    const now = Date.now();
    const d7 = Date.parse(computeModifiedAfter("7d")!);
    const d30 = Date.parse(computeModifiedAfter("30d")!);
    const year = Date.parse(computeModifiedAfter("year")!);

    expect(d7).toBeLessThan(now);
    expect(d30).toBeLessThan(d7);
    expect(new Date(year).getUTCMonth()).toBe(0);
    expect(new Date(year).getUTCDate()).toBe(1);
  });
});

describe("sourceKindLabel", () => {
  it("maps every SourceKind to a readable label", () => {
    expect(sourceKindLabel("local_fs")).toBe("Local");
    expect(sourceKindLabel("box")).toBe("Box Cloud");
    expect(sourceKindLabel("google_drive")).toBe("Google Drive");
    expect(sourceKindLabel("onedrive")).toBe("OneDrive");
    expect(sourceKindLabel("imap")).toBe("Email (IMAP)");
    expect(sourceKindLabel("sftp")).toBe("NAS / SFTP");
  });
});
