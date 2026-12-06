import { describe, expect, it } from "vitest";
import { isGridBackgroundContextTarget } from "./gridBackgroundContext";

describe("isGridBackgroundContextTarget", () => {
  it("rejects non-elements and targets outside the root", () => {
    const root = document.createElement("div");
    expect(isGridBackgroundContextTarget(null, root)).toBe(false);
    const outside = document.createElement("span");
    expect(isGridBackgroundContextTarget(outside, root)).toBe(false);
  });

  it("accepts the scroll root and virtual padding areas", () => {
    const root = document.createElement("div");
    const pad = document.createElement("div");
    root.appendChild(pad);
    document.body.appendChild(root);
    expect(isGridBackgroundContextTarget(root, root)).toBe(true);
    expect(isGridBackgroundContextTarget(pad, root)).toBe(true);
    root.remove();
  });

  it("rejects file and folder rows", () => {
    const root = document.createElement("div");
    const file = document.createElement("button");
    file.dataset.fileId = "3";
    const folder = document.createElement("button");
    folder.dataset.folderId = "4";
    root.append(file, folder);
    expect(isGridBackgroundContextTarget(file, root)).toBe(false);
    expect(isGridBackgroundContextTarget(folder, root)).toBe(false);
  });

  it("rejects sort headers", () => {
    const root = document.createElement("div");
    const header = document.createElement("button");
    header.dataset.sortHeader = "name";
    root.appendChild(header);
    expect(isGridBackgroundContextTarget(header, root)).toBe(false);
  });
});