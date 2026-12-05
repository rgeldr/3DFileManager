/** @param {string} clause Braced import list without surrounding braces */
export function parseNamedImports(clause) {
  const found = [];
  for (const part of clause.split(",")) {
    const trimmed = part.trim();
    if (!trimmed || /^type\s+/.test(trimmed)) continue;
    const [exported, local] = trimmed.split(/\s+as\s+/).map((item) => item.trim());
    found.push({ exported, local: local || exported });
  }
  return found;
}