import { readFileSync, writeFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

/** YY.M.N — month 1–12 without a leading zero (valid semver). */
export const versionPattern = /^(\d{2})\.(1[0-2]|[1-9])\.([1-9]\d*)$/;

/** @returns {{ year: string, month: number, patch: number } | null} */
export function parseProjectVersion(version) {
  const match = versionPattern.exec(version);
  if (!match) return null;
  return { year: match[1], month: Number(match[2]), patch: Number(match[3]) };
}

/** @param {Date} [date] */
export function currentPrefixAt(date = new Date()) {
  const year = String(date.getFullYear() % 100).padStart(2, "0");
  const month = date.getMonth() + 1;
  return `${year}.${month}`;
}

/** True when `version` is YY.M.N for the calendar month of `date`. */
export function isCurrentMonthVersion(version, date = new Date()) {
  const parsed = parseProjectVersion(version);
  if (!parsed) return false;
  return `${parsed.year}.${parsed.month}` === currentPrefixAt(date);
}

/** Pure bump: same calendar month increments N; month rollover starts at .1 */
export function bumpNextVersion(current, date = new Date()) {
  const parsed = parseProjectVersion(current);
  if (!parsed) throw new Error(`${current} is not YY.M.N`);
  const prefix = currentPrefixAt(date);
  const currentPrefix = `${parsed.year}.${parsed.month}`;
  return currentPrefix === prefix
    ? `${prefix}.${parsed.patch + 1}`
    : `${prefix}.1`;
}

const files = {
  pkg: new URL("../package.json", import.meta.url),
  lock: new URL("../package-lock.json", import.meta.url),
  tauri: new URL("../src-tauri/tauri.conf.json", import.meta.url),
  cargo: new URL("../src-tauri/Cargo.toml", import.meta.url),
  cargoLock: new URL("../src-tauri/Cargo.lock", import.meta.url),
};

function read(url) {
  return readFileSync(url, "utf8");
}

function currentPrefix() {
  return currentPrefixAt();
}

function versions() {
  const pkg = JSON.parse(read(files.pkg)).version;
  const tauri = JSON.parse(read(files.tauri)).version;
  const cargo = read(files.cargo).match(/^version = "([^"]+)"/m)?.[1];
  return { "package.json": pkg, "tauri.conf.json": tauri, "Cargo.toml": cargo };
}

function fail(message) {
  console.error(message);
  process.exit(1);
}

function agreedVersion() {
  const found = versions();
  const values = Object.values(found);
  if (values.some((value) => value == null)) {
    fail("Could not read a project version.");
  }
  const unique = new Set(values);
  if (unique.size !== 1) {
    fail(`Versions differ:\n${Object.entries(found).map(([file, value]) => `  ${file}: ${value}`).join("\n")}`);
  }
  const version = values[0];
  if (!parseProjectVersion(version)) {
    fail(`${version} is not YY.M.N. Example: 27.1.1 or 26.12.1`);
  }
  return version;
}

function check() {
  const version = agreedVersion();
  const expected = currentPrefix();
  if (!isCurrentMonthVersion(version)) {
    fail(`${version} is not this month (${expected}). Run npm run version:bump`);
  }
  console.log(version);
}

/** @returns {{ ok: true, tag: string } | { ok: false, message: string }} */
export function validateReleaseTag(tag, projectVersion) {
  if (tag == null || String(tag).trim() === "") {
    return { ok: false, message: "Missing tag." };
  }
  const raw = String(tag).trim();
  if (raw.startsWith("v")) {
    return {
      ok: false,
      message: `Tag ${raw} must not use a v prefix. Use ${raw.slice(1)} instead.`,
    };
  }
  if (raw !== projectVersion) {
    return {
      ok: false,
      message: `Tag ${raw} does not match project version ${projectVersion}.`,
    };
  }
  return { ok: true, tag: raw };
}

function checkTag() {
  const projectVersion = agreedVersion();
  const tag = process.argv[3] ?? process.env.GITHUB_REF_NAME ?? process.env.TAG;
  const result = validateReleaseTag(tag, projectVersion);
  if (!result.ok) {
    fail(result.message);
  }
  console.log(result.tag);
}

export function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

export function replaceVersionNear(text, anchor, current, next, maxGapLines = 6) {
  const newline = text.includes("\r\n") ? "\r\n" : "\n";
  const lines = text.split(/\r?\n/);
  const anchorIndex = lines.findIndex((line) => line.includes(anchor));
  if (anchorIndex < 0) {
    throw new Error(`Could not find ${JSON.stringify(anchor)}`);
  }
  const needle = `"version": "${current}"`;
  const limit = Math.min(lines.length, anchorIndex + maxGapLines + 1);
  for (let i = anchorIndex; i < limit; i += 1) {
    if (!lines[i].includes(needle)) continue;
    lines[i] = lines[i].replace(needle, `"version": "${next}"`);
    return lines.join(newline);
  }
  throw new Error(`Could not find version ${current} near ${JSON.stringify(anchor)}`);
}

export function replaceOnce(text, from, to) {
  const pattern = from.split("\n").map(escapeRegExp).join("\\r?\\n");
  const match = new RegExp(pattern).exec(text);
  if (!match) {
    throw new Error(`Could not find ${JSON.stringify(from)}`);
  }
  const newline = match[0].includes("\r\n") ? "\r\n" : "\n";
  const replacement = to.split("\n").join(newline);
  return text.slice(0, match.index) + replacement + text.slice(match.index + match[0].length);
}

function bump() {
  const current = agreedVersion();
  const next = bumpNextVersion(current);

  let updates;
  try {
  let lock = read(files.lock);
  lock = replaceOnce(lock, `"name": "3d-file-library",\n  "version": "${current}"`, `"name": "3d-file-library",\n  "version": "${next}"`);
  lock = replaceOnce(lock, `"name": "3d-file-library",\n      "version": "${current}"`, `"name": "3d-file-library",\n      "version": "${next}"`);
  updates = [
    [files.pkg, replaceVersionNear(read(files.pkg), `"name": "3d-file-library"`, current, next)],
    [files.lock, lock],
    [files.tauri, replaceOnce(
      read(files.tauri),
      `"productName": "3D File Library",\n  "version": "${current}"`,
      `"productName": "3D File Library",\n  "version": "${next}"`,
    )],
    [files.cargo, replaceOnce(read(files.cargo), `version = "${current}"`, `version = "${next}"`)],
    [files.cargoLock, replaceOnce(
      read(files.cargoLock),
      `name = "file-library"\nversion = "${current}"`,
      `name = "file-library"\nversion = "${next}"`,
    )],
  ];
  } catch (err) {
    fail(err instanceof Error ? err.message : String(err));
  }
  for (const [url, text] of updates) writeFileSync(url, text);
  console.log(`${current} -> ${next}`);
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href;
if (isMain) {
  const command = process.argv[2];
  if (command === "check") check();
  else if (command === "bump") bump();
  else if (command === "check-tag") checkTag();
  else fail("Use: node scripts/version.mjs check|bump|check-tag [tag]");
}
