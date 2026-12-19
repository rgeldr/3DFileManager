# MCP Server

3D File Library can expose a **local MCP (Model Context Protocol)** HTTP server so Cursor (or another MCP client) can search untagged files and write tags.

## Safety

- Listens on **127.0.0.1** only (default port **17340**).
- No API keys. Host and Origin headers must be loopback.
- Disabled by default. Turn it on under **Help → MCP Server…**

## Cursor setup

1. Open **Help → MCP Server…**, enable the server, and copy the JSON configuration.
2. Paste into your Cursor MCP settings (`mcpServers` entry key: `3d-file-library`).
3. In Cursor, call `search_files` with `untagged_only: true`, then `get_file`, `add_file_tags`, and optionally `update_file_meta`.

## Tools (v1)

| Tool | Purpose |
| --- | --- |
| `search_files` | Query the catalog (supports `untagged_only`) |
| `get_file` | One file by id or `stored_relpath` |
| `list_tags` | Tag names and counts |
| `add_file_tags` | Merge tags |
| `set_file_tags` | Replace tags |
| `update_file_meta` | Creator and notes |
| `get_library_stats` | File/folder totals |

Endpoint: `http://127.0.0.1:<port>/mcp` (Streamable HTTP JSON-RPC).