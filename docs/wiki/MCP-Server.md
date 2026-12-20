# MCP Server

The app can expose an experimental [Model Context Protocol](https://modelcontextprotocol.io/) server on your PC so **Cursor** (or another local MCP client) can search the catalog, read thumbnails, and update tags, creator, notes, and print status. There is no in-app AI or API key—tagging logic runs in Cursor.

## Turn it on

1. Open **3D File Library** and choose a **library folder** (MCP tools require a catalog).
2. Open **Help → MCP Server…**
3. Check **Enable MCP server**. On a fresh install MCP is **off** until you enable it.
4. Note the **Port** (default **17340**). Change it only if another app uses that port; blur the field to apply.
5. Confirm status shows **Running on 127.0.0.1:***port* when enabled.
6. Click **Copy JSON** (or copy the read-only configuration textarea). Keep the app running while Cursor uses MCP.

To stop MCP, clear **Enable MCP server** or quit the app.

## Cursor `mcp.json`

Add the server to Cursor’s MCP configuration (project `.cursor/mcp.json`, user-level `mcp.json`, or **Cursor Settings → MCP**, depending on your Cursor version). The JSON in the dialog matches what **Copy JSON** places on the clipboard:

```json
{
  "mcpServers": {
    "3d-file-library": {
      "url": "http://127.0.0.1:17340/mcp"
    }
  }
}
```

Replace `17340` with the port shown in **Help → MCP Server…** if you changed it.

Restart or reload MCP in Cursor if it does not connect immediately.

## Security

- **Local only:** the server binds **127.0.0.1**, not your LAN. Requests must use a loopback `Host` header (`127.0.0.1` or `localhost`).
- **No password** on loopback.
- **Experimental:** any process on your machine that can reach the URL can read and change catalog metadata (tags, creator, notes, print status, print log rows).

## Auto-tag workflow in Cursor

Typical batch tagging:

1. **Find work:** `search_files` with `untagged_only: true` (optional `query`, `folder_id`, `limit`, `offset`).
2. **Inspect:** `get_file` with `id` (preferred) or `stored_relpath`. Set `include_thumbnail: true` when you need the PNG preview for vision-style tagging.
3. **Tag:** `add_file_tags` to merge tags, or `set_file_tags` to replace the whole set.
4. **Creator / notes (optional):** `update_file_meta` with `creator` and/or `notes`.
5. **Refresh:** the desktop app refreshes lists when tags change, same as editing in the inspector.

Prefer short, consistent tag names—the app deduplicates tags case-insensitively. Thumbnails are read-only over MCP. Use catalog `id` or `stored_relpath` from search results; do not guess library paths on disk.

## MCP tools

| Tool | Use |
| --- | --- |
| `search_files` | List files; `untagged_only: true` for auto-tag queues; `print_filter` for status (`want`, `queued`, …), `ever-printed`, or `never-printed` |
| `get_file` | Metadata and optional thumbnail as a PNG data URL (`thumbnail_data_url`) |
| `list_tags` | Existing tags and file counts |
| `add_file_tags` | Merge tags onto one or more files |
| `set_file_tags` | Replace all tags on one file |
| `update_file_meta` | Set `creator` and/or `notes` |
| `get_library_stats` | File and folder totals |
| `set_print_status` | Set pipeline status (`unprinted`, `want`, `queued`, `printing`, `printed`, `failed`) |
| `log_print_event` | Append a print history row |
| `list_print_events` | Read print log for one file |

## Troubleshooting

| Problem | Check |
| --- | --- |
| Cursor cannot connect | App running, MCP enabled, port matches `mcp.json`, nothing else bound to that port |
| Empty search results | Library folder set; try without filters; confirm files are in the catalog |
| Tags do not appear in the UI | Another window may need a moment to refresh; confirm the tool call succeeded |

See also [Print lifecycle](https://github.com/rgeldr/3DFileManager/wiki/Print-Lifecycle) for status and queue features exposed through MCP.