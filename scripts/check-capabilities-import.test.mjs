import assert from "node:assert/strict";
import { parseNamedImports } from "./check-capabilities-imports.mjs";

assert.deepEqual(parseNamedImports("check, type Update"), [
  { exported: "check", local: "check" },
]);

assert.deepEqual(parseNamedImports("getCurrentWebviewWindow as webview"), [
  { exported: "getCurrentWebviewWindow", local: "webview" },
]);

assert.deepEqual(parseNamedImports("type Foo"), []);

console.log("check-capabilities-import.test.mjs ok");