# 3D File Library

3D File Library is a Windows app for keeping FDM and resin print files in one folder. You can browse that folder, tag files, preview meshes, drag a file into a slicer, stage files from a Downloads folder, track print status and history, monitor LAN printers, and optionally expose the catalog to **Cursor** over MCP for auto-tagging.

Installers are on [GitHub Releases](https://github.com/rgeldr/3DFileManager/releases). Building and publishing a release are described in the [README Release section](https://github.com/rgeldr/3DFileManager#release): `npm run version:bump`, merge to `main`, `git tag <version>`, `git push origin <version>` with no `v` prefix. The Actions secret `TAURI_SIGNING_PRIVATE_KEY` is the key file contents, plus the password secret when the key has one.

## Guides

- [Getting Started](https://github.com/rgeldr/3DFileManager/wiki/Getting-Started)
- [Importing](https://github.com/rgeldr/3DFileManager/wiki/Importing)
- [Organizing Files](https://github.com/rgeldr/3DFileManager/wiki/Organizing-Files)
- [Searching and Filtering](https://github.com/rgeldr/3DFileManager/wiki/Searching-and-Filtering)
- [Preview and Details](https://github.com/rgeldr/3DFileManager/wiki/Preview-and-Details)
- [Library Maintenance](https://github.com/rgeldr/3DFileManager/wiki/Library-Maintenance)
- [MCP Server](https://github.com/rgeldr/3DFileManager/wiki/MCP-Server) (Cursor auto-tagging)
- [Print lifecycle](https://github.com/rgeldr/3DFileManager/wiki/Print-Lifecycle) (status, log, Kanban queue)
- [Printers](https://github.com/rgeldr/3DFileManager/wiki/Printers) (Bambu A1 and Moonraker monitoring)
- [Updating](https://github.com/rgeldr/3DFileManager/wiki/Updating)
