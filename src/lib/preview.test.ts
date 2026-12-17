import { describe, it, expect } from "vitest";
import { formatJsonPreview, parseCsvPreview } from "./preview";

describe("formatJsonPreview", () => {
  it("pretty-prints valid JSON", () => {
    expect(formatJsonPreview('{"a":1,"b":[2,3]}')).toBe(
      '{\n  "a": 1,\n  "b": [\n    2,\n    3\n  ]\n}'
    );
  });

  it("returns original text when JSON is invalid or truncated", () => {
    expect(formatJsonPreview('{"a": 1')).toBe('{"a": 1');
  });
});

describe("parseCsvPreview", () => {
  it("parses comma-separated rows including quoted fields", () => {
    const csv = 'Name,Role,Note\n"Alice, A.",Engineer,"Uses ""BIM"""\nBob,Architect,Lead';
    expect(parseCsvPreview(csv)).toEqual([
      ["Name", "Role", "Note"],
      ["Alice, A.", "Engineer", 'Uses "BIM"'],
      ["Bob", "Architect", "Lead"],
    ]);
  });

  it("parses tab-separated rows and respects maxRows", () => {
    const tsv = "Col1\tCol2\n1\t2\n3\t4\n5\t6";
    expect(parseCsvPreview(tsv, 2)).toEqual([
      ["Col1", "Col2"],
      ["1", "2"],
    ]);
  });
});
