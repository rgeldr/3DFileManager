import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

const dir = dirname(fileURLToPath(import.meta.url));
const indexCss = readFileSync(join(dir, "index.css"), "utf8");
const queueCss = readFileSync(join(dir, "print-queue.css"), "utf8");
const tokens = readFileSync(join(dir, "tokens.css"), "utf8");

describe("print queue styles", () => {
  it("imports token-based queue columns for dark and light themes", () => {
    expect(indexCss).toContain('@import "./print-queue.css"');
    expect(queueCss).toContain(".print-queue-board");
    expect(queueCss).toContain("var(--print-queue-column-bg)");
    expect(tokens).toContain("--print-queue-column-bg");
    expect(tokens).toContain("--print-queue-card-bg");
    expect(tokens).toContain(':root[data-theme="dark"]');
    expect(tokens).toContain(':root[data-theme="light"]');
    expect(queueCss).toContain("var(--print-queue-card-bg)");
    expect(queueCss).toContain(".print-queue-column.is-drop-target");
    expect(queueCss).toContain("var(--color-accent)");
    expect(queueCss).toContain(".print-queue-drag-ghost");
    expect(queueCss).toMatch(/\.print-queue-card\s*\{[^}]*user-select:\s*none/s);
    expect(queueCss).toContain("cursor: grab");
    expect(queueCss).toContain("cursor: grabbing");
    expect(queueCss).toContain(".print-queue-card-header");
    expect(queueCss).toContain(".print-queue-card-remove");
    expect(queueCss).toContain("var(--color-text-muted)");
    expect(queueCss).toContain("var(--color-text)");
    expect(queueCss).toContain("var(--color-border)");
    expect(queueCss).toMatch(/\.print-queue-card-remove\s*\{[^}]*min-width:\s*24px/s);
    expect(queueCss).toMatch(/\.print-queue-card-remove\s*\{[^}]*min-height:\s*24px/s);
    expect(queueCss).toContain(".print-queue-card-remove:focus-visible");
  });
});
