import { renameSpacedReleaseFiles } from "./release-publish.mjs";
import { join } from "node:path";

const dir = join("src-tauri", "target", "release", "bundle", "nsis");
const renamed = renameSpacedReleaseFiles(dir);
for (const name of renamed) console.log(name);