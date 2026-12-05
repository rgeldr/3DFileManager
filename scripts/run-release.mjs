import { spawnSync } from "node:child_process";
import { releaseChildEnv } from "./release-publish.mjs";

const result = releaseChildEnv(process.env, process.env.RELEASE_NOTES_INPUT);
if (!result.ok) {
  console.error(result.message);
  process.exit(1);
}

const child = spawnSync("npm", ["run", "release"], {
  stdio: "inherit",
  env: result.env,
  shell: true,
});
process.exit(child.status ?? 1);