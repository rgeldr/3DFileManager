import { existsSync, readdirSync, renameSync } from "node:fs";
import { join } from "node:path";

/** GitHub Actions tag filters for YY.M.N (no v prefix, semver month 1–12). `+` is one or more of the preceding class. */
export const releaseTagPatterns = [
  "[0-9][0-9].[1-9].[1-9]",
  "[0-9][0-9].[1-9].[1-9][0-9]+",
  "[0-9][0-9].1[0-2].[1-9]",
  "[0-9][0-9].1[0-2].[1-9][0-9]+",
];

function escapeLiteral(char) {
  return /[\\^$+?.()|[\]{}]/.test(char) ? `\\${char}` : char;
}

/** GitHub Actions filter pattern (entire-string glob, not regex). */
export function githubFilterMatches(pattern, value) {
  let index = 0;
  let source = "^";
  while (index < pattern.length) {
    if (pattern.startsWith("**", index)) {
      source += ".*";
      index += 2;
      continue;
    }
    if (pattern[index] === "*") {
      source += "[^/]*";
      index += 1;
      continue;
    }
    if (pattern[index] === "[") {
      const end = pattern.indexOf("]", index + 1);
      if (end < 0) return false;
      let piece = pattern.slice(index, end + 1);
      index = end + 1;
      if (pattern[index] === "+" || pattern[index] === "?") {
        piece += pattern[index];
        index += 1;
      }
      source += piece;
      continue;
    }
    const char = pattern[index];
    index += 1;
    let quantifier = "";
    if ((pattern[index] === "+" || pattern[index] === "?") && char !== "\\") {
      quantifier = pattern[index];
      index += 1;
    }
    source += escapeLiteral(char) + quantifier;
  }
  return new RegExp(`${source}$`).test(value);
}

export function matchesReleaseTag(tag) {
  return releaseTagPatterns.some((pattern) => githubFilterMatches(pattern, tag));
}

export function releaseNotes(raw, version) {
  if (typeof raw === "string" && raw.trim() !== "") return raw.trim();
  return `Release ${version}`;
}

export function updaterDownloadUrl(version, productName = "3D File Library") {
  const asset = `${productName}_${version}_x64-setup.exe`.replaceAll(" ", ".");
  return {
    asset,
    url: `https://github.com/rgeldr/3DFileManager/releases/download/${version}/${asset}`,
  };
}

/** Env for `npm run release`. Blank password and notes stay unset so Tauri and latest.json keep their defaults. */
export function releaseChildEnv(parent, notesInput) {
  const check = assertSigningPrivateKey(parent.TAURI_SIGNING_PRIVATE_KEY);
  if (!check.ok) return check;
  const env = { ...parent };
  delete env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  delete env.RELEASE_NOTES;
  delete env.RELEASE_NOTES_INPUT;
  const password = parent.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;
  if (typeof password === "string" && password.trim() !== "") {
    env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = password;
  }
  if (typeof notesInput === "string" && notesInput.trim() !== "") {
    env.RELEASE_NOTES = notesInput.trim();
  }
  return { ok: true, env };
}

export function assertSigningPrivateKey(value) {
  if (typeof value !== "string" || value.trim() === "") {
    return {
      ok: false,
      message: "TAURI_SIGNING_PRIVATE_KEY is not set. Add the key contents as a repository Actions secret.",
    };
  }
  return { ok: true };
}

export function githubAssetName(fileName) {
  return fileName.replaceAll(" ", ".");
}

/** Rename installer files so GitHub asset names match latest.json (spaces become dots). */
export function renameSpacedReleaseFiles(dir) {
  if (!existsSync(dir)) throw new Error(`Missing release directory ${dir}`);
  const renamed = [];
  for (const name of readdirSync(dir)) {
    if (!name.includes(" ")) continue;
    const next = githubAssetName(name);
    const destination = join(dir, next);
    if (existsSync(destination)) throw new Error(`Refusing to replace ${destination}`);
    renameSync(join(dir, name), destination);
    renamed.push(next);
  }
  return renamed;
}