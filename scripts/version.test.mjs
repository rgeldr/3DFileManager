import assert from "node:assert/strict";
import { replaceOnce, replaceVersionNear, validateReleaseTag } from "./version.mjs";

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

console.log("version.test.mjs ok");
