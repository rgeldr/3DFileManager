import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { releaseNotes, updaterDownloadUrl } from "./release-publish.mjs";

const conf = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const version = conf.version;
const name = conf.productName ?? "3D File Library";
const dir = join("src-tauri", "target", "release", "bundle", "nsis");
const exe = `${name}_${version}_x64-setup.exe`;
const sigPath = join(dir, `${exe}.sig`);

if (!existsSync(sigPath)) {
  console.error(`Missing ${sigPath}. Build first with signing keys set.`);
  process.exit(1);
}

const { url } = updaterDownloadUrl(version, name);
const manifest = {
  version,
  notes: releaseNotes(process.env.RELEASE_NOTES, version),
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64-nsis": {
      signature: readFileSync(sigPath, "utf8").trim(),
      url,
    },
  },
};

writeFileSync(join(dir, "latest.json"), JSON.stringify(manifest, null, 2));
console.log(`Wrote ${join(dir, "latest.json")}`);