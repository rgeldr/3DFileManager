import type { CSSProperties } from "react";
import { useEffect, useState } from "react";
import { api } from "../api";
import { usePreviewSplitter } from "../hooks/usePreviewSplitter";
import type { FileRow, FolderRow, PrintEventRow, TagCount } from "../types";
import { PRINT_STATUSES, printStatusLabel } from "../lib/printStatus";
import { appendCommaTags, commaTagOptions, tagFieldKey } from "../lib/commaTags";
import { displayTagColor } from "../lib/tagColor";
import { TagChip } from "./TagChip";
import { formatFileDate } from "./FileGridRows";
import { Viewer } from "./Viewer";

export function PinIcon({ pinned }: { pinned: boolean }) {
  return (
    <svg
      className="inspector-pin-icon"
      width="14"
      height="14"
      viewBox="0 0 16 16"
      aria-hidden="true"
      focusable="false"
    >
      <path
        fill={pinned ? "currentColor" : "none"}
        stroke="currentColor"
        strokeWidth="1.25"
        strokeLinejoin="round"
        d="M8 1.5 10.2 5.2h2.3l-1.7 1.7 1.5 4.1L8 9.3l-4.3 1.7 1.5-4.1L3.5 5.2h2.3L8 1.5z"
      />
      <path
        fill="none"
        stroke="currentColor"
        strokeWidth="1.25"
        strokeLinecap="round"
        d="M8 9.5v5"
      />
    </svg>
  );
}

export function Inspector({
  file,
  folders,
  creators,
  knownTags,
  tagCounts = [],
  onSave,
  onDelete,
  onLogPrint,
  onPrintChanged,
  onError,
  previewHeight,
  onPreviewHeight,
  pinned,
  onPinnedChange,
}: {
  file: FileRow | null;
  folders: FolderRow[];
  creators: string[];
  knownTags: string[];
  tagCounts?: TagCount[];
  onSave: (file: FileRow, tags: string[]) => void;
  onDelete: (id: number) => void;
  onLogPrint?: (file: FileRow) => void;
  onPrintChanged?: () => void;
  onError?: (message: string) => void;
  previewHeight: number;
  onPreviewHeight: (height: number) => void;
  pinned: boolean;
  onPinnedChange: (pinned: boolean) => void;
}) {
  const [sortName, setSortName] = useState("");
  const [creator, setCreator] = useState("");
  const [notes, setNotes] = useState("");
  const [folderId, setFolderId] = useState<string>("root");
  const [tagText, setTagText] = useState("");
  const [tags, setTags] = useState<string[]>([]);
  const [printEvents, setPrintEvents] = useState<PrintEventRow[]>([]);
  const split = usePreviewSplitter(previewHeight, onPreviewHeight);
  const previewStyle = { "--preview-height": `${split.displayed}px` } as CSSProperties;

  const fileId = file?.id ?? null;
  const fileSortName = file?.sortName ?? "";
  const fileCreator = file?.creator ?? "";
  const fileNotes = file?.notes ?? "";
  const fileFolderId = file?.folderId ?? null;
  const fileTagsKey = file?.tags.join("\0") ?? "";
  const filePrintStatus = file?.printStatus ?? "";
  const filePrintCount = file?.printCount ?? 0;
  const fileLastPrintedAt = file?.lastPrintedAt ?? null;

  useEffect(() => {
    if (fileId == null) return;
    setSortName(fileSortName);
    setCreator(fileCreator);
    setNotes(fileNotes);
    setFolderId(fileFolderId == null ? "root" : String(fileFolderId));
    setTags(fileTagsKey === "" ? [] : fileTagsKey.split("\0"));
    setTagText("");
  }, [fileId, fileSortName, fileCreator, fileNotes, fileFolderId, fileTagsKey]);

  useEffect(() => {
    if (fileId == null) {
      setPrintEvents([]);
      return;
    }
    let cancelled = false;
    void api.listPrintEvents(fileId).then((rows) => {
      if (!cancelled) setPrintEvents(rows);
    }).catch((err: unknown) => {
      if (!cancelled) {
        setPrintEvents([]);
        onError?.(String(err));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [fileId, filePrintStatus, filePrintCount, fileLastPrintedAt, onError]);

  const pinButton = (
    <button
      type="button"
      className="inspector-pin"
      aria-pressed={pinned}
      aria-label={pinned ? "Unpin details" : "Pin details open"}
      title={pinned ? "Unpin details" : "Pin details open"}
      onClick={() => onPinnedChange(!pinned)}
    >
      <PinIcon pinned={pinned} />
    </button>
  );

  if (!pinned) {
    return (
      <aside className="inspector collapsed" data-pinned="false">
        <div className="inspector-head">{pinButton}</div>
      </aside>
    );
  }

  if (!file) {
    return (
      <aside ref={split.paneRef} className="inspector" data-pinned="true">
        <div className="inspector-head">{pinButton}</div>
        <div className="empty inspector-body">Select a file to edit its details and preview.</div>
      </aside>
    );
  }

  return (
    <aside ref={split.paneRef} className="inspector" style={previewStyle} data-pinned="true">
      <div className="inspector-head">{pinButton}</div>
      <Viewer file={file} />
      <div
        className="preview-splitter"
        role="separator"
        aria-orientation="horizontal"
        aria-label="Resize preview"
        aria-valuemin={split.bounds.min}
        aria-valuemax={split.bounds.max}
        aria-valuenow={split.displayed}
        tabIndex={0}
        onPointerDown={split.onPointerDown}
        onKeyDown={split.onKeyDown}
        onDoubleClick={split.onDoubleClick}
      />
      <form
        className="inspector-body"
        onSubmit={(event) => {
          event.preventDefault();
          const nextTags = appendCommaTags(tags, tagText);
          setTags(nextTags);
          setTagText("");
          onSave(
            {
              ...file,
              sortName,
              creator,
              notes,
              folderId: folderId === "root" ? null : Number(folderId),
            },
            nextTags,
          );
        }}
      >
        <label>
          Sort name
          <input value={sortName} onChange={(event) => setSortName(event.target.value)} />
        </label>
        <label>
          Creator
          <input
            list="creators"
            value={creator}
            onChange={(event) => setCreator(event.target.value)}
          />
          <datalist id="creators">
            {creators.map((item) => (
              <option key={item} value={item} />
            ))}
          </datalist>
        </label>
        <label>
          Folder
          <select value={folderId} onChange={(event) => setFolderId(event.target.value)}>
            <option value="root">Library root</option>
            {folderId !== "root" && !folders.some((folder) => String(folder.id) === folderId) ? (
              <option value={folderId}>Folder not in the list</option>
            ) : null}
            {folders.map((folder) => (
              <option key={folder.id} value={folder.id}>
                {folder.relpath}
              </option>
            ))}
          </select>
        </label>
        <label>
          Tags
          <div className="tags">
            {tags.map((tag) => (
              <TagChip
                key={tag}
                name={tag}
                color={displayTagColor(tag, tagCounts)}
                onClick={() => setTags(tags.filter((item) => item !== tag))}
              />
            ))}
          </div>
          <input
            list="tags"
            value={tagText}
            placeholder="Add a tag"
            onChange={(event) => setTagText(event.target.value)}
            onKeyDown={(event) => {
              const next = tagFieldKey(tags, tagText, event.key);
              if (!next) return;
              event.preventDefault();
              setTags(next.tags);
              setTagText(next.text);
            }}
          />
          <datalist id="tags">
            {commaTagOptions(tagText, knownTags).map((tag) => (
              <option key={tag} value={tag} />
            ))}
          </datalist>
        </label>
        <label>
          Notes
          <textarea rows={4} value={notes} onChange={(event) => setNotes(event.target.value)} />
        </label>
        <label>
          Last Modified
          <span>{file.mtime > 0 ? formatFileDate(file.mtime) : "Unknown"}</span>
        </label>
        <label>
          Print status
          <select
            aria-label="Print status"
            value={file.printStatus}
            onChange={(event) => {
              const status = event.target.value;
              void api.setPrintStatus(file.id, status).then(() => onPrintChanged?.()).catch((err: unknown) => onError?.(String(err)));
            }}
          >
            {PRINT_STATUSES.map((status) => (
              <option key={status} value={status}>
                {printStatusLabel(status)}
              </option>
            ))}
          </select>
        </label>
        <div className="print-history">
          <div className="row">
            <strong>Print history</strong>
            <button type="button" onClick={() => onLogPrint?.(file)}>
              Log print
            </button>
          </div>
          {printEvents.length === 0 ? <p className="muted">No print history yet.</p> : null}
          {printEvents.map((event) => (
            <div key={event.id} className="print-history-row">
              <span>
                {event.outcome} ×{event.quantity}
                {event.material ? ` · ${event.material}` : ""}
                {event.printer ? ` · ${event.printer}` : ""}
                {event.durationSecs != null ? ` · ${event.durationSecs}s` : ""}
              </span>
              <button
                type="button"
                aria-label="Delete print event"
                onClick={() => {
                  void api.deletePrintEvent(event.id).then(() => {
                    setPrintEvents((rows) => rows.filter((row) => row.id !== event.id));
                    onPrintChanged?.();
                  }).catch((err: unknown) => onError?.(String(err)));
                }}
              >
                Delete
              </button>
            </div>
          ))}
        </div>
        <p className="muted">File name: {file.originalName}</p>
        {file.sourceArchive ? <p className="muted">From archive: {file.sourceArchive}</p> : null}
        <div className="row">
          <button type="submit" className="primary">Save</button>
          <button type="button" onClick={() => void api.openInDefaultApp(file.id)}>Open</button>
          <button type="button" onClick={() => void api.revealFile(file.id)}>
            Show in Explorer
          </button>
          <button type="button" onClick={() => onDelete(file.id)}>Delete</button>
        </div>
      </form>
    </aside>
  );
}
