import { describe, expect, it } from "vitest";
import { isGridBackgroundContextTarget, isGridScrollbarPoint } from "./gridBackgroundContext";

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
    const header = document.createElement("div");
    header.dataset.sortHeader = "";
    const label = document.createElement("button");
    header.appendChild(label);
    root.appendChild(header);
    expect(isGridBackgroundContextTarget(label, root)).toBe(false);
  });

  it("treats a text node in the padding as background and a text node in a file as not", () => {
    const root = document.createElement("div");
    const pad = document.createElement("span");
    pad.appendChild(document.createTextNode("empty"));
    const file = document.createElement("button");
    file.dataset.fileId = "3";
    file.appendChild(document.createTextNode("part.stl"));
    root.append(pad, file);
    expect(isGridBackgroundContextTarget(pad.firstChild, root)).toBe(true);
    expect(isGridBackgroundContextTarget(file.firstChild, root)).toBe(false);
  });

  it("leaves inputs and editable fields to the native menu", () => {
    const root = document.createElement("div");
    const input = document.createElement("input");
    const area = document.createElement("textarea");
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    root.append(input, area, editable);
    expect(isGridBackgroundContextTarget(input, root)).toBe(false);
    expect(isGridBackgroundContextTarget(area, root)).toBe(false);
    expect(isGridBackgroundContextTarget(editable, root)).toBe(false);
  });

  it("ignores the scrollbar gutter", () => {
    const root = document.createElement("div");
    root.getBoundingClientRect = () =>
      ({ left: 0, top: 0, right: 100, bottom: 100, width: 100, height: 100, x: 0, y: 0, toJSON() {} });
    Object.defineProperty(root, "clientWidth", { value: 84 });
    Object.defineProperty(root, "clientHeight", { value: 84 });
    Object.defineProperty(root, "clientLeft", { value: 0 });
    Object.defineProperty(root, "clientTop", { value: 0 });
    expect(isGridScrollbarPoint(root, { clientX: 90, clientY: 10 })).toBe(true);
    expect(isGridBackgroundContextTarget(root, root, { clientX: 90, clientY: 10 })).toBe(false);
    expect(isGridBackgroundContextTarget(root, root, { clientX: 10, clientY: 10 })).toBe(true);
  });
});