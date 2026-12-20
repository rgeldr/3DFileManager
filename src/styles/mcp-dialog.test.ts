import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const dir = dirname(fileURLToPath(import.meta.url));
const indexCss = readFileSync(join(dir, "index.css"), "utf8");
const mcpCss = readFileSync(join(dir, "mcp-dialog.css"), "utf8");

describe("MCP dialog styles", () => {
  it("imports token-based MCP dialog rules for dark and light themes", () => {
    expect(indexCss).toContain('@import "./mcp-dialog.css"');
    expect(mcpCss).toContain(".mcp-dialog");
    expect(mcpCss).toContain("var(--color-bg-input)");
    expect(mcpCss).toContain("var(--color-text)");
    expect(mcpCss).toContain("var(--color-bg-sunken)");
  });
});
