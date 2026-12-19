# End-user setup: MCP auto-tagging, print lifecycle, and print queue

**Purpose.** Copy this document into `README.md` and the GitHub Wiki **after** the MCP / print-lifecycle stacked PRs merge. Implementation PRs **must not** edit `README.md` or `docs/wiki/*` to avoid merge conflicts across parallel stacks.

**Defaults (locked):** MCP off at first launch; loopback `127.0.0.1`; default port **17340**; Cursor generates tags (no in-app AI keys).

---

## 1. MCP server (Cursor auto-tagging)

### Turn it on in the app

1. Open **3D File Library** and choose a **library folder** (MCP tools need a catalog).
2. Open **Help → MCP Server…**
3. Enable **MCP Server**.
4. Note the port (default **17340**). Change it only if another app uses that port.
5. Confirm status shows the server **running** on `http://127.0.0.1:<port>/mcp`.
6. Click **Copy configuration** (or copy the JSON shown). Keep the app running while Cursor uses MCP.

To stop MCP, disable the toggle or quit the app.

### Cursor `mcp.json`

Add the server to Cursor's MCP configuration (location depends on your Cursor version; often **Cursor Settings → MCP** or a project/user `mcp.json`).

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

### What the server allows

- **Local only:** binds `127.0.0.1`, not your LAN.
- **Experimental:** any client on your machine that can reach the URL can read and change library metadata (tags, creator, notes; print status after those features ship).
- **No password** on loopback.

### Auto-tag workflow in Cursor

Use the app's MCP tools from a Cursor Agent chat (tool names must match the app build).

1. **Find work:** `search_files` with `untagged_only: true` (and optional `query`, `folder_id`, `limit` / `offset`).
2. **Inspect:** `get_file` with `id` (preferred) or `stored_relpath`. Set `include_thumbnail: true` only when you need the PNG preview for vision-style tagging.
3. **Tag:** `add_file_tags` to merge tags, or `set_file_tags` to replace the whole set.
4. **Creator / notes (optional):** `update_file_meta` with `creator` and/or `notes`.
5. **Refresh:** The desktop app refreshes lists when tags change (same as editing in the inspector).

**Tips**

- Prefer short, consistent tag names; the app already deduplicates tags case-insensitively.
- Thumbnails are **read-only** over MCP; the app generates thumbs in the background.
- Do not point MCP at a library path manually—always use catalog `id` or `stored_relpath` from search results.

### MCP tools (tagging stack)

| Tool | Use |
| --- | --- |
| `search_files` | List files; `untagged_only: true` for auto-tag queues |
| `get_file` | Metadata + optional thumbnail base64 |
| `list_tags` | Existing tags and counts |
| `add_file_tags` | Merge tags onto files |
| `set_file_tags` | Replace all tags on a file |
| `update_file_meta` | Set `creator` / `notes` |
| `get_library_stats` | Counts for planning batch work |

After the print-lifecycle stack merges, the same server also exposes print tools (see section 4).

---

## 2. Print lifecycle (Want → Printed / Failed)

### Statuses

Each **catalog file** has one status:

| Status | Meaning |
| --- | --- |
| **Not printed** (`unprinted`) | Default; not in the print pipeline |
| **Want** | You intend to print it |
| **Queued** | Ready for the printer / slicer queue |
| **Printing** | Actively printing |
| **Printed** | Last outcome succeeded (badge may show **Printed ×N**) |
| **Failed** | Last outcome failed |

`Want → Queued → Printing → Printed` or **Failed** is the usual forward path. You can also set status from the inspector or context menu.

### Where to manage prints

- **Badge** on grid/list/details rows (hidden when untouched **Not printed**).
- **Inspector:** status dropdown, **Log print…**, and **history** list (reprints, notes, material, printer, optional duration).
- **Toolbar:** **Print status** filter (same area as Tags / Types).
- **Right-click** files: **Set print status…** and **Log print…** (works with multi-select like bulk tags).

### Logging a print (full log)

1. Select a file (or use **Log print…** from the context menu).
2. Open **Log print…**
3. Choose **outcome:** Printed, Failed, or Cancelled.
4. Set **quantity**, **date/time**, optional **material**, **printer**, **notes**, and **duration** (seconds).
5. Save.

**Cancelled** while status was **Printing** returns the file to **Queued** (Printventory-style behavior).

History is per file; delete a row from the inspector history if you need to correct a mistake (counts recalculate from remaining **Printed** events).

---

## 3. Print queue Kanban board

After the print stack (including Kanban PR) merges:

1. Open the **Print queue…** entry from the app menu (exact placement: **View** or **Help** in the shipped build).
2. Columns: **Want | Queued | Printing | Printed | Failed**.
3. **Drag** a card to another column to change status.
4. On **Want** / **Queued** cards, use **Start print** to move to **Printing**.

The board is a visual queue; logging a completed job (section 2) still adds the detailed history row.

Works in **dark** and **light** theme (status colors use app theme tokens).

---

## 4. MCP after print features ship

Additional tools on the same URL:

| Tool | Use |
| --- | --- |
| `set_print_status` | Move a file along the pipeline |
| `log_print_event` | Append a history row |
| `list_print_events` | Read log for one file |
| `search_files` | Also accepts `print_filter` (status / ever-printed / never-printed) |

---

## 5. Wiki page drafts (paste after merge)

### Wiki: MCP Server

Use section 1 of this file. Title: **MCP Server**. Link from wiki **Home** under Guides.

### Wiki: Print lifecycle

Use sections 2 and 3. Suggested titles: **Print lifecycle** and **Print queue board**, or one combined **Printing workflow** page.

### README snippet

Under **Features** or a new **Cursor MCP** section, add a short pointer:

> **Cursor MCP:** Enable **Help → MCP Server…**, add `http://127.0.0.1:17340/mcp` to Cursor, and use MCP tools to tag untagged files. See the wiki for print lifecycle and the print queue board.

Do not duplicate the full JSON and workflows in README if the wiki holds the detail—link to wiki pages instead.

---

## 6. Troubleshooting

| Problem | Check |
| --- | --- |
| Cursor cannot connect | App running, MCP enabled, port matches `mcp.json`, firewall not blocking loopback |
| Empty search results | Library folder set; try without filters; confirm files exist in catalog |
| Tags do not appear in UI | Another window open—switch focus or wait for refresh; confirm `add_file_tags` succeeded |
| Kanban empty | No files in pipeline statuses—set **Want** or **Queued** on some files first |
