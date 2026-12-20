import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const dir = dirname(fileURLToPath(import.meta.url));
const indexCss = readFileSync(join(dir, "index.css"), "utf8");
const printCss = readFileSync(join(dir, "print-status.css"), "utf8");
const tokens = readFileSync(join(dir, "tokens.css"), "utf8");

describe("print status styles", () => {
  it("imports token-based print badges for dark and light themes", () => {
    expect(indexCss).toContain('@import "./print-status.css"');
    expect(printCss).toContain(".print-status-badge");
    expect(printCss).toContain("var(--print-badge-bg)");
    expect(tokens).toContain("--print-want-bg");
    expect(tokens).toContain(':root[data-theme="dark"]');
    expect(tokens).toContain(':root[data-theme="light"]');
  });
});
