import { describe, expect, it } from "vitest";
import {
  browseIsFiltered,
  centerSubfolders,
  folderInSearchScope,
  folderNameMatchesTokens,
  gridFolderRows,
  searchQueryTokens,
  defaultSortDirection,
  filterTagOptions,
  gridEmptyMessage,
  libraryListScope,
  libraryRefreshKey,
  tagCountScope,
  librarySearchLimit,
  LIBRARY_SEARCH_LIMIT,
  truncateLibraryList,
  truncatedSearchMessage,
  moveTagHighlight,
  nextSort,
  sortFromDropdown,
  tagFilterBadge,
  tagFilterKeyAction,
  toggleTagId,
} from "./tagFilter";
import type { FolderRow } from "../types";
import type { TagCount } from "../types";

const tags: TagCount[] = [
  { id: 2, name: "Beta", fileCount: 4 },
  { id: 1, name: "alpha", fileCount: 1 },
  { id: 3, name: "Terrain", fileCount: 0 },
];

describe("browseIsFiltered and sortFromDropdown", () => {
  it("treats letters, a creator, and selected tags or types as filters", () => {
    expect(browseIsFiltered({ query: "...", creator: "", selectedTagCount: 0, selectedTypeCount: 0 })).toBe(false);
    expect(browseIsFiltered({ query: "a", creator: "", selectedTagCount: 0, selectedTypeCount: 0 })).toBe(true);
    expect(browseIsFiltered({ query: "", creator: "Ada", selectedTagCount: 0, selectedTypeCount: 0 })).toBe(true);
    expect(browseIsFiltered({ query: "", creator: "", selectedTagCount: 2, selectedTypeCount: 0 })).toBe(true);
    expect(browseIsFiltered({ query: "", creator: "", selectedTagCount: 0, selectedTypeCount: 1 })).toBe(true);
  });

  it("defaultSortDirection and sortFromDropdown use ascending names and descending dates", () => {
    expect(defaultSortDirection("name")).toBe("asc");
    expect(defaultSortDirection("creator")).toBe("asc");
    expect(defaultSortDirection("size")).toBe("desc");
    expect(defaultSortDirection("modified")).toBe("desc");
    expect(defaultSortDirection("date")).toBe("desc");
    expect(sortFromDropdown("creator")).toEqual({ field: "creator", direction: "asc" });
    expect(sortFromDropdown("date")).toEqual({ field: "date", direction: "desc" });
  });
});

describe("filterTagOptions", () => {
  it("sorts tags A-Z and keeps every tag when the query is blank", () => {
    expect(filterTagOptions(tags, "  ").map((tag) => tag.name)).toEqual(["alpha", "Beta", "Terrain"]);
  });

  it("filters the list by a case-insensitive substring", () => {
    expect(filterTagOptions(tags, "ER").map((tag) => tag.id)).toEqual([3]);
    expect(filterTagOptions(tags, "alp").map((tag) => tag.name)).toEqual(["alpha"]);
  });
});

describe("toggleTagId", () => {
  it("adds a tag and removes it on the next toggle", () => {
    expect(toggleTagId([2], 1)).toEqual([2, 1]);
    expect(toggleTagId([2, 1], 1)).toEqual([2]);
  });
});

describe("tagFilterBadge", () => {
  it("shows a count only while tags are selected", () => {
    expect(tagFilterBadge(0)).toBe("Tags");
    expect(tagFilterBadge(3)).toBe("Tags (3)");
  });
});

describe("libraryListScope", () => {
  const folder = { type: "folder" as const, id: 9 };

  it("does not query the catalog on Downloads", () => {
    expect(
      libraryListScope({
        browse: { type: "downloads" },
        query: "orc",
        creator: "x",
        selectedTagCount: 2,
        selectedTypeCount: 1,
        scope: "library",
      }),
    ).toEqual({ folder: "downloads", folderId: null, creator: "" });
  });

  it("searches the whole library for a tag filter and leaves a blank creator blank", () => {
    expect(libraryListScope({ browse: folder, query: "", creator: "", selectedTagCount: 1, selectedTypeCount: 0, scope: "library" })).toEqual({
      folder: "all",
      folderId: null,
      creator: "",
    });
    expect(libraryListScope({ browse: folder, query: "orc", creator: "Artisan Guild", selectedTagCount: 2, selectedTypeCount: 1, scope: "library" })).toEqual({
      folder: "all",
      folderId: null,
      creator: "Artisan Guild",
    });
    expect(libraryListScope({ browse: folder, query: "", creator: "", selectedTagCount: 0, selectedTypeCount: 1, scope: "library" })).toEqual({
      folder: "all",
      folderId: null,
      creator: "",
    });
  });

  it("keeps an unfiltered browse inside the current folder", () => {
    expect(libraryListScope({ browse: folder, query: "", creator: "", selectedTagCount: 0, selectedTypeCount: 0, scope: "library" })).toEqual({
      folder: "id",
      folderId: 9,
      creator: "",
    });
    expect(libraryListScope({ browse: { type: "root" }, query: "   ", creator: "", selectedTagCount: 0, selectedTypeCount: 0, scope: "library" }).folder).toBe("root");
  });

  it("counts every library tag when the scope is the entire library", () => {
    const listed = libraryListScope({
      browse: { type: "root" },
      query: "",
      creator: "",
      selectedTagCount: 0,
      selectedTypeCount: 0,
      scope: "library",
    });
    expect(tagCountScope({ listed, query: "", scope: "library" })).toEqual({
      folder: "all",
      folderId: null,
      query: "",
      creator: "",
    });
    const inFolder = libraryListScope({
      browse: folder,
      query: "",
      creator: "Ada",
      selectedTagCount: 0,
      selectedTypeCount: 0,
      scope: "library",
    });
    expect(tagCountScope({ listed: inFolder, query: "", scope: "library" })).toEqual({
      folder: "all",
      folderId: null,
      query: "",
      creator: "Ada",
    });
  });

  it("keeps the current folder for tag counts and still asks for every tag", () => {
    const listed = libraryListScope({
      browse: folder,
      query: "",
      creator: "",
      selectedTagCount: 0,
      selectedTypeCount: 0,
      scope: "folder",
    });
    expect(tagCountScope({ listed, query: "", scope: "folder" })).toEqual({
      folder: "id",
      folderId: 9,
      query: "",
      creator: "",
    });
  });

  it("limits filtered search to the folder subtree when scope is folder", () => {
    const folder = { type: "folder" as const, id: 9 };
    expect(libraryListScope({ browse: folder, query: "orc", creator: "", selectedTagCount: 0, selectedTypeCount: 0, scope: "folder" })).toEqual({
      folder: "subtree",
      folderId: 9,
      creator: "",
    });
    expect(libraryListScope({ browse: { type: "root" }, query: "orc", creator: "", selectedTagCount: 0, selectedTypeCount: 0, scope: "folder" }).folder).toBe("all");
  });
});

describe("searchQueryTokens", () => {
  it("mirrors fts_match tokenization", () => {
    expect(searchQueryTokens("hello world")).toEqual(["hello", "world"]);
    expect(searchQueryTokens("Gate_1!")).toEqual(["Gate1"]);
    expect(searchQueryTokens("  ")).toEqual([]);
    expect(searchQueryTokens("***")).toEqual([]);
  });
});

describe("folderNameMatchesTokens", () => {
  it("matches word-prefix tokens case-insensitively", () => {
    expect(folderNameMatchesTokens("MTG Life Counter", ["MTG"])).toBe(true);
    expect(folderNameMatchesTokens("MTG_Life_Counter", ["MTG"])).toBe(true);
    expect(folderNameMatchesTokens("MTG Life Counter", ["Life"])).toBe(true);
    expect(folderNameMatchesTokens("MTG Life Counter", ["TG"])).toBe(false);
    expect(folderNameMatchesTokens("MTG Life Counter", ["MTG", "Life"])).toBe(true);
  });
});

describe("folderInSearchScope", () => {
  const folders: FolderRow[] = [
    { id: 1, parentId: null, name: "Games", relpath: "Games", sortOrder: 0 },
    { id: 2, parentId: 1, name: "MTG Life Counter", relpath: "Games/MTG Life Counter", sortOrder: 0 },
    { id: 3, parentId: null, name: "Terrain", relpath: "Terrain", sortOrder: 1 },
  ];

  it("includes every folder for entire-library search and at the library root", () => {
    expect(folderInSearchScope(folders, 2, { type: "folder", id: 3 }, "library")).toBe(true);
    expect(folderInSearchScope(folders, 2, { type: "root" }, "folder")).toBe(true);
  });

  it("keeps descendants, drops the open folder, and rejects folders outside the subtree", () => {
    expect(folderInSearchScope(folders, 2, { type: "folder", id: 1 }, "folder")).toBe(true);
    expect(folderInSearchScope(folders, 1, { type: "folder", id: 1 }, "folder")).toBe(false);
    expect(folderInSearchScope(folders, 2, { type: "folder", id: 3 }, "folder")).toBe(false);
  });

  it("returns false when a parent row is missing from the tree", () => {
    expect(folderInSearchScope(folders, 99, { type: "folder", id: 1 }, "folder")).toBe(false);
  });
});

describe("gridFolderRows", () => {
  const folders: FolderRow[] = [
    { id: 1, parentId: null, name: "Games", relpath: "Games", sortOrder: 0 },
    { id: 2, parentId: 1, name: "MTG Life Counter", relpath: "Games/MTG Life Counter", sortOrder: 0 },
    { id: 3, parentId: null, name: "Terrain", relpath: "Terrain", sortOrder: 1 },
  ];

  it("returns direct children when the query is empty", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }).map((row) => row.name),
    ).toEqual(["Games", "Terrain"]);
  });

  it("returns nested name matches for an entire-library search", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }).map((row) => row.name),
    ).toEqual(["MTG Life Counter"]);
  });

  it("limits current-folder scope to descendants and hides folders when creator is set", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "folder", id: 1 },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "folder",
      }).map((row) => row.name),
    ).toEqual(["MTG Life Counter"]);
    expect(
      gridFolderRows({
        folders,
        browse: { type: "folder", id: 1 },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "folder",
      }).some((row) => row.id === 1),
    ).toBe(false);
    expect(
      gridFolderRows({
        folders,
        browse: { type: "folder", id: 3 },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "folder",
      }),
    ).toEqual([]);
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "MTG",
        creator: "Ada",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }),
    ).toEqual([]);
  });

  it("sorts folder search hits by name", () => {
    const many: FolderRow[] = [
      { id: 10, parentId: null, name: "Zulu Mods", relpath: "Zulu Mods", sortOrder: 0 },
      { id: 11, parentId: null, name: "Alpha Mods", relpath: "Alpha Mods", sortOrder: 1 },
      { id: 12, parentId: null, name: "Beta Mods", relpath: "Beta Mods", sortOrder: 2 },
    ];
    expect(
      gridFolderRows({
        folders: many,
        browse: { type: "root" },
        query: "mod",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }).map((row) => row.name),
    ).toEqual(["Alpha Mods", "Beta Mods", "Zulu Mods"]);
  });

  it("hides folder rows when a print filter is active", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
        printFilter: "want",
      }),
    ).toEqual([]);
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
        printFilter: "want",
      }),
    ).toEqual([]);
  });

  it("hides folder hits when tag or type filters are active", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "MTG",
        creator: "",
        selectedTagCount: 1,
        selectedTypeCount: 0,
        scope: "library",
      }),
    ).toEqual([]);
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 1,
        scope: "library",
      }),
    ).toEqual([]);
  });

  it("includes matches outside the open folder for entire-library search and at the library root", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "folder", id: 3 },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }).map((row) => row.name),
    ).toEqual(["MTG Life Counter"]);
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "folder",
      }).map((row) => row.name),
    ).toEqual(["MTG Life Counter"]);
  });

  it("matches folder names only, not parent path segments", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "Games",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }).map((row) => row.name),
    ).toEqual(["Games"]);
  });

  it("keeps direct-child folders when the query has no letters or numbers", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "root" },
        query: "***",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }).map((row) => row.name),
    ).toEqual(["Games", "Terrain"]);
  });

  it("returns no folder rows while browsing Downloads", () => {
    expect(
      gridFolderRows({
        folders,
        browse: { type: "downloads" },
        query: "MTG",
        creator: "",
        selectedTagCount: 0,
        selectedTypeCount: 0,
        scope: "library",
      }),
    ).toEqual([]);
  });
});

describe("centerSubfolders", () => {
  const folders: FolderRow[] = [
    { id: 1, parentId: null, name: "Beta", relpath: "Beta", sortOrder: 0 },
    { id: 2, parentId: null, name: "alpha", relpath: "alpha", sortOrder: 1 },
    { id: 3, parentId: 1, name: "Nested", relpath: "Beta/Nested", sortOrder: 0 },
  ];

  it("lists direct children at the library root in name order", () => {
    expect(centerSubfolders({ folders, browse: { type: "root" }, query: "", creator: "", selectedTagCount: 0, selectedTypeCount: 0 }).map((f) => f.name)).toEqual(["alpha", "Beta"]);
  });

  it("hides subfolders while any filter is active", () => {
    expect(centerSubfolders({ folders, browse: { type: "root" }, query: "x", creator: "", selectedTagCount: 0, selectedTypeCount: 0 })).toEqual([]);
    expect(centerSubfolders({ folders, browse: { type: "folder", id: 1 }, query: "x", creator: "", selectedTagCount: 0, selectedTypeCount: 0 })).toEqual([]);
  });
});

describe("nextSort", () => {
  it("flips direction on the active field and resets on a new field", () => {
    expect(nextSort({ field: "name", direction: "asc" }, "name")).toEqual({ field: "name", direction: "desc" });
    expect(nextSort({ field: "name", direction: "asc" }, "size")).toEqual({ field: "size", direction: "desc" });
  });
});

describe("libraryRefreshKey", () => {
  const base = {
    browse: { type: "folder" as const, id: 4 },
    query: "",
    creator: "",
    selectedTagIds: [2, 1],
    selectedTypeIds: ["jpg", "stl"],
    tagMatch: "any",
    sort: { field: "name" as const, direction: "asc" as const },
    scope: "library" as const,
  };

  it("stays the same until a list input changes", () => {
    expect(libraryRefreshKey(base)).toBe(libraryRefreshKey({ ...base, selectedTagIds: [1, 2], selectedTypeIds: ["stl", "jpg"] }));
    expect(libraryRefreshKey(base)).not.toBe(libraryRefreshKey({ ...base, browse: { type: "folder", id: 5 } }));
    expect(libraryRefreshKey(base)).not.toBe(libraryRefreshKey({ ...base, query: "lion" }));
    expect(libraryRefreshKey(base)).not.toBe(libraryRefreshKey({ ...base, scope: "folder" }));
    expect(libraryRefreshKey(base)).not.toBe(libraryRefreshKey({ ...base, printFilter: "want" }));
  });
});

describe("entire library search limit", () => {
  it("caps only an entire-library search and says when the page is cut off", () => {
    expect(librarySearchLimit("all")).toBe(LIBRARY_SEARCH_LIMIT);
    expect(librarySearchLimit("root")).toBeUndefined();
    expect(librarySearchLimit("id")).toBeUndefined();
    expect(librarySearchLimit("subtree")).toBeUndefined();
    const rows = [1, 2, 3];
    expect(truncateLibraryList(rows, undefined)).toEqual({ rows, truncated: false });
    expect(truncateLibraryList(rows, 3)).toEqual({ rows, truncated: false });
    expect(truncateLibraryList(rows, 2)).toEqual({ rows: [1, 2], truncated: true });
    expect(truncatedSearchMessage(LIBRARY_SEARCH_LIMIT)).toBe(
      "Showing the first 5000 matches. Narrow the search to see the rest.",
    );
  });
});

describe("gridEmptyMessage", () => {
  it("explains an empty tag filter instead of calling the folder empty", () => {
    expect(gridEmptyMessage({ selectedTagCount: 1, selectedTypeCount: 0, creator: "", query: "" })).toBe("No files match the selected tags");
    expect(gridEmptyMessage({ selectedTagCount: 0, selectedTypeCount: 1, creator: "", query: "" })).toBe("No files match the selected types");
    expect(gridEmptyMessage({ selectedTagCount: 1, selectedTypeCount: 1, creator: "", query: "" })).toBe("No files match the current filters");
    expect(gridEmptyMessage({ selectedTagCount: 0, selectedTypeCount: 0, creator: "Artisan Guild", query: "" })).toBe("No files match the current filters");
    expect(gridEmptyMessage({ selectedTagCount: 0, selectedTypeCount: 0, creator: "", query: "" })).toBe("This folder is empty. Drop files here to import them.");
  });
});

describe("tag filter keyboard", () => {
  it("moves the highlight and clamps at the ends", () => {
    expect(moveTagHighlight(0, 3, "up")).toBe(0);
    expect(moveTagHighlight(0, 3, "down")).toBe(1);
    expect(moveTagHighlight(2, 3, "down")).toBe(2);
    expect(moveTagHighlight(4, 0, "down")).toBe(0);
  });

  it("closes on escape, moves on arrows, and toggles with space outside the search box", () => {
    const row = { inSearch: false, highlight: 1, length: 3 };
    expect(tagFilterKeyAction({ ...row, key: "Escape" })).toBe("close");
    expect(tagFilterKeyAction({ ...row, key: "ArrowDown" })).toBe("down");
    expect(tagFilterKeyAction({ ...row, key: "ArrowUp" })).toBe("up");
    expect(tagFilterKeyAction({ ...row, key: " " })).toBe("toggle");
    expect(tagFilterKeyAction({ ...row, key: " ", inSearch: true })).toBe("type");
    expect(tagFilterKeyAction({ ...row, key: " ", length: 0 })).toBe("type");
    expect(tagFilterKeyAction({ ...row, key: "a" })).toBe("type");
  });
});
