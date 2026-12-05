import { assertSigningPrivateKey } from "./release-publish.mjs";

const result = assertSigningPrivateKey(process.env.TAURI_SIGNING_PRIVATE_KEY);
if (!result.ok) {
  console.error(result.message);
  process.exit(1);
}