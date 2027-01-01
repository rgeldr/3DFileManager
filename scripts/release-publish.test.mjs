import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import {
  assertSigningPrivateKey,
  githubFilterMatches,
  matchesReleaseTag,
  releaseNotes,
  releaseTagPatterns,
  releaseChildEnv,
  renameSpacedReleaseFiles,
  updaterDownloadUrl,
} from "./release-publish.mjs";
import { parseProjectVersion } from "./version.mjs";

assert.equal(githubFilterMatches("v[12].[0-9]+.[0-9]+", "v1.10.1"), true);
assert.equal(githubFilterMatches("v[12].[0-9]+.[0-9]+", "v2.0.0"), true);
assert.equal(githubFilterMatches("v[12].[0-9]+.[0-9]+", "v3.0.0"), false);
assert.equal(githubFilterMatches("v2*", "v2.9"), true);
assert.equal(githubFilterMatches("main", "main"), true);
assert.equal(githubFilterMatches("main", "mainline"), false);
assert.equal(githubFilterMatches("*.jsx?", "page.js"), true);
assert.equal(githubFilterMatches("*.jsx?", "page.jsx"), true);

for (const tag of ["26.12.1", "27.1.1", "27.1.10", "26.1.2", "26.9.1", "26.10.1", "26.11.2", "27.10.1", "26.12.10", "26.12.100"]) {
  assert.equal(matchesReleaseTag(tag), true, tag);
  assert.ok(parseProjectVersion(tag), tag);
}
for (const tag of [
  "v26.12.1",
  "V26.12.1",
  "26.12.1-rc",
  "26.13.1",
  "26.00.1",
  "27.01.1",
  "26.01.2",
  "26.12.0",
  "26.12",
  "6.12.1",
  "26.12.01",
  "26.foo",
  "26.",
]) {
  assert.equal(matchesReleaseTag(tag), false, tag);
  assert.equal(parseProjectVersion(tag), null, tag);
}

const workflow = readFileSync(new URL("../.github/workflows/release.yml", import.meta.url), "utf8");
for (const pattern of releaseTagPatterns) {
  assert.ok(workflow.includes(`"${pattern}"`), `release.yml missing tag pattern ${pattern}`);
}
assert.equal(workflow.includes('"[0-9][0-9].*"'), false);
assert.match(workflow, /contents:\s*write/);
assert.match(workflow, /fail_on_unmatched_files:\s*true/);
assert.match(workflow, /TAURI_SIGNING_PRIVATE_KEY:/);
assert.match(workflow, /require-signing-key\.mjs/);
assert.match(workflow, /rename-release-assets\.mjs/);
assert.match(workflow, /run-release\.mjs/);

const ci = readFileSync(new URL("../.github/workflows/ci.yml", import.meta.url), "utf8");
assert.match(ci, /contents:\s*read/);
assert.equal(/contents:\s*write/.test(ci), false);

assert.equal(releaseNotes(undefined, "26.12.1"), "Release 26.12.1");
assert.equal(releaseNotes("", "26.12.1"), "Release 26.12.1");
assert.equal(releaseNotes("   ", "26.12.1"), "Release 26.12.1");
assert.equal(releaseNotes(" Ship it ", "26.12.1"), "Ship it");

const asset = updaterDownloadUrl("26.11.2", "3D File Library");
assert.equal(asset.asset, "3D.File.Library_26.11.2_x64-setup.exe");
assert.equal(
  asset.url,
  "https://github.com/rgeldr/3DFileManager/releases/download/26.11.2/3D.File.Library_26.11.2_x64-setup.exe",
);

const conf = JSON.parse(readFileSync(new URL("../src-tauri/tauri.conf.json", import.meta.url), "utf8"));
assert.deepEqual(conf.plugins.updater.endpoints, [
  "https://github.com/rgeldr/3DFileManager/releases/latest/download/latest.json",
]);

assert.deepEqual(assertSigningPrivateKey(""), {
  ok: false,
  message: "TAURI_SIGNING_PRIVATE_KEY is not set. Add the key contents as a repository Actions secret.",
});
assert.deepEqual(assertSigningPrivateKey("   "), assertSigningPrivateKey(""));
assert.deepEqual(assertSigningPrivateKey(undefined), assertSigningPrivateKey(""));
assert.deepEqual(assertSigningPrivateKey("dW50cnVzdGVk"), { ok: true });

const child = releaseChildEnv(
  { PATH: "/bin", TAURI_SIGNING_PRIVATE_KEY: "line\n", TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" },
  "",
);
assert.equal(child.ok, true);
assert.equal(child.env.TAURI_SIGNING_PRIVATE_KEY, "line\n");
assert.equal("TAURI_SIGNING_PRIVATE_KEY_PASSWORD" in child.env, false);
assert.equal("RELEASE_NOTES" in child.env, false);
assert.equal(child.env.PATH, "/bin");

const withSecrets = releaseChildEnv(
  { TAURI_SIGNING_PRIVATE_KEY: "key", TAURI_SIGNING_PRIVATE_KEY_PASSWORD: " pw " },
  " notes ",
);
assert.equal(withSecrets.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD, " pw ");
assert.equal(withSecrets.env.RELEASE_NOTES, "notes");

const missingKey = releaseChildEnv({ TAURI_SIGNING_PRIVATE_KEY: "  " }, "");
assert.equal(missingKey.ok, false);

const blankPassword = releaseChildEnv(
  { TAURI_SIGNING_PRIVATE_KEY: "key", TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "   " },
  "   ",
);
assert.equal(blankPassword.ok, true);
assert.equal("TAURI_SIGNING_PRIVATE_KEY_PASSWORD" in blankPassword.env, false);
assert.equal("RELEASE_NOTES" in blankPassword.env, false);

const dir = mkdtempSync(join(tmpdir(), "release-assets-"));
mkdirSync(dir, { recursive: true });
writeFileSync(join(dir, "3D File Library_26.12.1_x64-setup.exe"), "exe");
writeFileSync(join(dir, "3D File Library_26.12.1_x64-setup.exe.sig"), "sig");
writeFileSync(join(dir, "latest.json"), "{}");
const renamed = renameSpacedReleaseFiles(dir);
assert.deepEqual(renamed.sort(), [
  "3D.File.Library_26.12.1_x64-setup.exe",
  "3D.File.Library_26.12.1_x64-setup.exe.sig",
]);
assert.equal(readFileSync(join(dir, "3D.File.Library_26.12.1_x64-setup.exe"), "utf8"), "exe");
assert.equal(readFileSync(join(dir, "latest.json"), "utf8"), "{}");

console.log("release-publish.test.mjs ok");