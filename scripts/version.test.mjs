import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import {
  bumpNextVersion,
  currentPrefixAt,
  isCurrentMonthVersion,
  parseProjectVersion,
  replaceOnce,
  replaceVersionNear,
  validateReleaseTag,
} from "./version.mjs";

const lf = `{
  "name": "3d-file-library",
  "version": "26.10.2",
  "other": { "version": "9.9.9" }
}`;

const crlf = lf.replace(/\n/g, "\r\n");

const nextLf = replaceOnce(
  lf,
  `"name": "3d-file-library",\n  "version": "26.10.2"`,
  `"name": "3d-file-library",\n  "version": "26.10.3"`,
);
assert.match(nextLf, /"version": "26.10.3"/);
assert.match(nextLf, /"other": { "version": "9.9.9" }/);

const nextCrlf = replaceOnce(
  crlf,
  `"name": "3d-file-library",\n  "version": "26.10.2"`,
  `"name": "3d-file-library",\n  "version": "26.10.3"`,
);
assert.ok(nextCrlf.includes("\r\n"));
assert.match(nextCrlf, /"version": "26.10.3"/);

let threw = false;
try {
  replaceOnce(lf, `"name": "3d-file-library",\n  "version": "26.10.9"`, `"version": "26.10.3"`);
} catch {
  threw = true;
}
assert.equal(threw, true);

const withPrivate = `{
  "name": "3d-file-library",
  "private": true,
  "version": "26.10.4",
  "dependencies": { "left-pad": "26.10.4" }
}`;
const bumpedPrivate = replaceVersionNear(withPrivate, `"name": "3d-file-library"`, "26.10.4", "26.10.5");
assert.match(bumpedPrivate, /"private": true/);
assert.match(bumpedPrivate, /"version": "26.10.5"/);
assert.match(bumpedPrivate, /"left-pad": "26.10.4"/);

assert.deepEqual(validateReleaseTag("26.11.2", "26.11.2"), { ok: true, tag: "26.11.2" });
assert.deepEqual(validateReleaseTag(" 26.12.1 ", "26.12.1"), { ok: true, tag: "26.12.1" });

const mismatch = validateReleaseTag("26.11.3", "26.11.2");
assert.equal(mismatch.ok, false);
assert.match(mismatch.message, /does not match project version 26\.11\.2/);

const missing = validateReleaseTag("", "26.11.2");
assert.equal(missing.ok, false);
assert.match(missing.message, /Missing tag/);

const vPrefix = validateReleaseTag("v26.11.2", "26.11.2");
assert.equal(vPrefix.ok, false);
assert.match(vPrefix.message, /must not use a v prefix/);

const paddedV = validateReleaseTag(" v26.11.2 ", "26.11.2");
assert.equal(paddedV.ok, false);
assert.match(paddedV.message, /must not use a v prefix/);

const fullRef = validateReleaseTag("refs/tags/26.11.2", "26.11.2");
assert.equal(fullRef.ok, false);

const projectVersion = JSON.parse(readFileSync(new URL("../package.json", import.meta.url), "utf8")).version;

function runCheckTag(args, extraEnv = {}) {
  const env = { ...process.env, ...extraEnv };
  delete env.GITHUB_REF_NAME;
  delete env.TAG;
  Object.assign(env, extraEnv);
  return spawnSync(process.execPath, ["scripts/version.mjs", "check-tag", ...args], {
    encoding: "utf8",
    env,
  });
}

const missingCli = runCheckTag([]);
assert.notEqual(missingCli.status, 0);
assert.match(missingCli.stderr, /Missing tag/);

const vCli = runCheckTag([`v${projectVersion}`]);
assert.notEqual(vCli.status, 0);
assert.match(vCli.stderr, /must not use a v prefix/);

const matchCli = runCheckTag([projectVersion]);
assert.equal(matchCli.status, 0, matchCli.stderr);

const fromEnv = runCheckTag([], { GITHUB_REF_NAME: projectVersion });
assert.equal(fromEnv.status, 0, fromEnv.stderr);

const argvWins = runCheckTag(["0.0.0"], { GITHUB_REF_NAME: projectVersion });
assert.notEqual(argvWins.status, 0);

const jan2027 = new Date("2027-01-15T12:00:00Z");
assert.equal(currentPrefixAt(jan2027), "27.1");

const dec2026 = new Date("2026-12-15T12:00:00Z");
assert.equal(currentPrefixAt(dec2026), "26.12");

const oct2026 = new Date("2026-10-15T12:00:00Z");
assert.equal(currentPrefixAt(oct2026), "26.10");

assert.deepEqual(parseProjectVersion("27.1.1"), { year: "27", month: 1, patch: 1 });
assert.deepEqual(parseProjectVersion("26.12.6"), { year: "26", month: 12, patch: 6 });
assert.deepEqual(parseProjectVersion("26.10.1"), { year: "26", month: 10, patch: 1 });
assert.deepEqual(parseProjectVersion("26.11.2"), { year: "26", month: 11, patch: 2 });
assert.equal(parseProjectVersion("27.01.1"), null);
assert.equal(parseProjectVersion("26.09.1"), null);
assert.equal(parseProjectVersion("26.12.0"), null);
assert.equal(parseProjectVersion("27.0.1"), null);
assert.equal(parseProjectVersion("27.13.1"), null);

assert.equal(bumpNextVersion("26.12.6", jan2027), "27.1.1");
assert.equal(bumpNextVersion("27.1.1", jan2027), "27.1.2");
assert.equal(bumpNextVersion("26.12.10", dec2026), "26.12.11");
assert.equal(bumpNextVersion("26.10.2", oct2026), "26.10.3");
assert.equal(bumpNextVersion("26.9.4", oct2026), "26.10.1");
assert.throws(() => bumpNextVersion("27.01.1", jan2027), /not YY\.M\.N/);

assert.equal(isCurrentMonthVersion("27.1.1", jan2027), true);
assert.equal(isCurrentMonthVersion("27.1.2", jan2027), true);
assert.equal(isCurrentMonthVersion("27.01.1", jan2027), false);
assert.equal(isCurrentMonthVersion("26.12.6", jan2027), false);
assert.equal(isCurrentMonthVersion("26.12.6", dec2026), true);
assert.equal(isCurrentMonthVersion("26.12.11", dec2026), true);
assert.equal(isCurrentMonthVersion("27.1.1", dec2026), false);
assert.equal(isCurrentMonthVersion("26.10.1", oct2026), true);
assert.equal(isCurrentMonthVersion("26.9.4", oct2026), false);

assert.deepEqual(validateReleaseTag("27.1.1", "27.1.1"), { ok: true, tag: "27.1.1" });

const checkCli = spawnSync(process.execPath, ["scripts/version.mjs", "check"], {
  encoding: "utf8",
});
assert.equal(checkCli.status, 0, checkCli.stderr);
assert.match(checkCli.stdout, new RegExp(`^${projectVersion}\\s*$`));

console.log("version.test.mjs ok");
