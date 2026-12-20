# Print lifecycle

Track where each catalog file sits in your print pipeline, log finished jobs, filter the library by status, and manage a Kanban-style queue.

## Statuses

Each **catalog file** has one pipeline status:

| Status | Internal value | Meaning |
| --- | --- | --- |
| **Unprinted** | `unprinted` | Default; not in the pipeline (badge hidden in the grid until you change status or log a print) |
| **Want** | `want` | You intend to print it |
| **Queued** | `queued` | Ready for the printer or slicer queue |
| **Printing** | `printing` | Actively printing |
| **Printed** | `printed` | Last outcome succeeded; badge shows **Printed ×N** when the successful-print count is greater than zero |
| **Failed** | `failed` | Last outcome failed |

The usual forward path is **Want → Queued → Printing → Printed** or **Failed**. You can set status from the inspector, context menu, Kanban board, or MCP `set_print_status`.

## Where to manage prints

- **Badge** on grid, list, and details rows (hidden for untouched **Unprinted** with no print history).
- **Inspector:** **Print status** dropdown, **Log print** button, and **Print history** list (outcome, quantity, material, printer, duration). Delete a history row with the row’s **Delete** button; counts recalculate from remaining **Printed** events.
- **Toolbar:** **Print** menu (same area as **Tags** and **File Types**) for status filters including **Ever printed** and **Never printed**.
- **Right-click** files: **Set print status…** and **Log print…** (multi-select works like bulk tags).
- **View → Print queue…** for the Kanban board (below).

Toolbar **Clear** resets search, file types, tags, creator, and the print filter together.

## Log print

1. Select a file, or choose **Log print…** from the context menu (multi-file applies the same log fields to each selected file).
2. In **Log print**, set **Outcome:** **Printed**, **Failed**, or **Cancelled**.
3. Set **Quantity**, **When**, and optionally **Material**, **Printer**, **Notes**, and **Duration (seconds)**.
4. Click **Save**.

**Cancelled** while status was **Printing** moves the file back to **Queued**; otherwise status stays as it was.

## Print queue board

1. Open **View → Print queue…**
2. Columns: **Want**, **Queued**, **Printing**, **Printed**, **Failed** (there is no **Unprinted** column).
3. **Drag** a card to another column to change status.
4. On **Want** and **Queued** cards, click **Start print** to move the file to **Printing**.

The board is a visual queue. **Log print** still records detailed history rows when a job finishes.

Status colors follow the app theme (dark and light).

## MCP

On the same MCP URL as [MCP Server](https://github.com/rgeldr/3DFileManager/wiki/MCP-Server), use `set_print_status`, `log_print_event`, `list_print_events`, and `search_files` with `print_filter`.

## Troubleshooting

| Problem | Check |
| --- | --- |
| Kanban looks empty | No files in **Want**, **Queued**, **Printing**, **Printed**, or **Failed**—set pipeline status on some files first |
| Badge missing | File is still **Unprinted** with no logged prints |