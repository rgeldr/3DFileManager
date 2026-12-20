# Searching and Filtering

The toolbar narrows the file list in the library. File counts in the **File Types**, **Tags**, and **Print** menus follow the current search, creator, and folder scope. These controls are disabled while **Downloads** is open; use column headers there to sort instead.

## Search

Type in **Search**. Each word matches the start of a word in the sort name, original file name, creator, notes, or tags. Matching **folders** (by folder name) are listed above matching files. **Entire library** and the library root search every folder; **Current folder** searches the open folder’s subtree. Double-click a folder result to open it; the search clears so you see that folder's contents. While a tag, creator, file-type, or **Print** filter is active, folder rows stay hidden and only files are listed. Press Escape while the search box is focused to clear the text.

**Current folder** limits the list to the folder open in the tree. **Entire library** searches every folder. The choice is saved.

## File types

Open **File Types** and check the extensions you want. The list is the extensions present in the current results, with a count for each. **Select none** clears the type filter.

## Tags

Open **Tags** and check one or more tags.

- **Any** shows files that have at least one of the checked tags.
- **All** shows files that have every checked tag.

**Clear** inside the menu unchecks the tags.

## Print status

Open **Print** and pick a pipeline status or history scope:

- Status values: **Unprinted**, **Want**, **Queued**, **Printing**, **Printed**, **Failed**
- **Ever printed** and **Never printed** match files with or without any successful **Printed** log row

**All prints** clears the print filter inside this menu. Pipeline details and the Kanban board are in [Print lifecycle](https://github.com/rgeldr/3DFileManager/wiki/Print-Lifecycle).

## Creator and sort

**Creator** limits the list to one creator, or **All creators**.

**Sort** orders the list by sort name, size, date modified, date added, or creator. In Details view, clicking a column header sorts by that column and a second click reverses it.

## Clear

**Clear** next to the search box is enabled while search, file types, tags, creator, or print status is set. It clears all five. It does not change the folder, the sort, or Current folder / Entire library.

When file types, tags, or a print filter hide every file, the empty grid also shows **Clear filters**. That button clears the file type, tag, and print selections and leaves search, creator, sort, and scope as they are. Search or creator alone can also produce “No files match the current filters”; in that case the empty-grid button is hidden and the toolbar **Clear** is the control that resets them.

An empty folder with no filters shows “This folder is empty. Drop files here to import them.”
