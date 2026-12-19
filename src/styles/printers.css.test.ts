import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const stylesDir = dirname(fileURLToPath(import.meta.url));
const printersCss = readFileSync(join(stylesDir, "printers.css"), "utf8");
const tokensCss = readFileSync(join(stylesDir, "tokens.css"), "utf8");
const indexCss = readFileSync(join(stylesDir, "index.css"), "utf8");

describe("printer status styles", () => {
  it("uses theme tokens instead of hardcoded colors", () => {
    expect(printersCss).toContain("var(--color-text)");
    expect(printersCss).toContain("var(--color-text-muted)");
    expect(printersCss).toContain("var(--color-bg-sidebar)");
    expect(printersCss).toContain("var(--color-accent)");
    expect(printersCss).not.toMatch(/#[0-9a-fA-F]{3,8}/);
  });

  it("keeps dark and light theme tokens available", () => {
    expect(tokensCss).toContain(':root[data-theme="dark"]');
    expect(tokensCss).toContain(':root[data-theme="light"]');
    expect(indexCss).toContain('@import "./printers.css"');
  });
});
