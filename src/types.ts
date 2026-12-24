export type GridSize = "medium" | "large" | "extraLarge";
export type ViewMode = GridSize | "list" | "details";
export type SearchScope = "library" | "folder";
export type SortField = "name" | "size" | "modified" | "date" | "creator";
export type SortDirection = "asc" | "desc";

export interface LibrarySort {
  field: SortField;
  direction: SortDirection;
}

export interface DetailsColumns {
  name: number;
  size: number;
  modified: number;
  added: number;
  creator: number;
}

export interface ExternalProgram {
  id: string;
  name: string;
  path: string;
}

export interface ProgramSuggestion {
  name: string;
  path: string | null;
}

export type PrinterKind = "bambuLan" | "moonraker";

export interface PrinterConfig {
  id: string;
  name: string;
  kind: PrinterKind;
  host: string;
  mqttPort: number;
  ftpsPort: number;
  moonrakerPort: number;
  serial: string;
  certFingerprint: string;
  enabled: boolean;
  profileNotes: string;
}

export interface PrinterListItem extends PrinterConfig {
  hasSecret: boolean;
}

export interface PrinterConnectionResult {
  message: string;
}

export type PrinterConnectionState = "offline" | "connecting" | "online" | "error";
export type PrinterMachineState =
  | "unknown"
  | "idle"
  | "preparing"
  | "printing"
  | "paused"
  | "finished"
  | "failed"
  | "cancelled";

export interface PrinterSnapshot {
  printerId: string;
  connection: PrinterConnectionState;
  machineState: PrinterMachineState;
  jobName: string | null;
  progressPercent: number | null;
  remainingSec: number | null;
  elapsedSec: number | null;
  nozzleC: number | null;
  nozzleTargetC: number | null;
  bedC: number | null;
  bedTargetC: number | null;
  statusMessage: string | null;
  revision: number;
  updatedAt: number;
}

export interface Settings {
  libraryRoot: string | null;
  theme: "dark" | "light";
  gridSize: ViewMode;
  sidebarWidth: number;
  inspectorWidth: number;
  previewHeight: number;
  thumbRetry: number;
  inspectorPinned: boolean;
  sidebarPinned: boolean;
  searchScope: SearchScope;
  detailsColumns: DetailsColumns;
  externalPrograms: ExternalProgram[];
  downloadsFolder: string | null;
  enableMcpServer: boolean;
  mcpPort: number;
  enableLanShare: boolean;
  lanPort: number;
  remoteLibrary: RemoteLibraryConnection | null;
}

export interface RemoteLibraryConnection {
  host: string;
  port: number;
  displayName: string;
}

export interface LanShareStatus {
  enabled: boolean;
  port: number;
  running: boolean;
  error: string | null;
  addresses: { host: string; port: number; kind: string }[];
  pendingPair: { requestId: string; clientName: string; clientAddress: string } | null;
}

export interface DiscoveredLanHost {
  name: string;
  host: string;
  port: number;
}

export interface PairedLanClient {
  id: string;
  name: string;
  address: string;
  tokenHash: string;
  pairedAt: number;
}

export interface McpStatus {
  enabled: boolean;
  port: number;
  running: boolean;
  error: string | null;
  clientConfigJson: string;
}

export interface DragReport {
  original: string;
  simplified: string;
  length: number;
  extendedPrefix: boolean;
  hasForwardSlash: boolean;
  exists: boolean;
  staged: boolean;
  dragPath: string;
  error: string | null;
}

export interface PreparedDrag {
  paths: string[];
  skipped: string[];
  reports: DragReport[];
  iconBytes: number;
}

export interface FolderDeleteStats {
  directChildFolders: number;
  directFiles: number;
  descendantFolders: number;
  descendantFiles: number;
}

export interface FolderRow {
  id: number;
  parentId: number | null;
  name: string;
  relpath: string;
  sortOrder: number;
}

export interface TagCount {
  id: number;
  name: string;
  fileCount: number;
  color?: string;
}

export interface TagColorChoice {
  id: number;
  name: string;
  color: string;
  autoColor: string;
  custom: boolean;
}

export interface TypeCount {
  id: string;
  label: string;
  exts: string[];
  fileCount: number;
}

export type TagMatchMode = "any" | "all";

export interface FileRow {
  id: number;
  originalName: string;
  sortName: string;
  storedRelpath: string;
  ext: string;
  sizeBytes: number;
  sha256: string;
  folderId: number | null;
  creator: string;
  notes: string;
  sourceArchive: string | null;
  importedAt: number;
  mtime: number;
  thumbStatus: "none" | "ok" | "unavailable" | "unhashed";
  missing: boolean;
  tags: string[];
  absolutePath: string;
  thumbPath: string | null;
  printStatus: string;
  printCount: number;
  lastPrintedAt: number | null;
}

export interface PrintQueueCard {
  id: number;
  sortName: string;
  printStatus: string;
  printCount: number;
}

export interface PrintQueueBoard {
  want: PrintQueueCard[];
  queued: PrintQueueCard[];
  printing: PrintQueueCard[];
  printed: PrintQueueCard[];
  failed: PrintQueueCard[];
}

export interface PrintEventRow {
  id: number;
  fileId: number;
  printedAt: number;
  outcome: string;
  quantity: number;
  notes: string;
  material: string;
  printer: string;
  durationSecs: number | null;
  createdAt: number;
}

export interface Bootstrap {
  settings: Settings;
  folders: FolderRow[];
  missingCount: number;
}

export interface LibraryStats {
  fileCount: number;
  folderCount: number;
  sizeBytes: number;
}

export interface ImportSummary {
  importedIds: number[];
  importedCount: number;
  duplicateCount: number;
  unsupportedCount: number;
  failed: string[];
  recycleCount: number;
  leftInPlace: number;
  cancelled: boolean;
  pendingHashCount: number;
}

export interface ThumbJob {
  kind: "done" | "skip" | "render";
  id: number;
  absolutePath: string;
  ext: string;
  sizeBytes: number;
}

export type Browse =
  | { type: "root" }
  | { type: "folder"; id: number }
  | { type: "downloads" };

export interface DownloadRow {
  name: string;
  relativeDir: string;
  ext: string;
  sizeBytes: number;
  mtime: number;
  absolutePath: string;
}

export type ListDownloadsResult =
  | { status: "unset" }
  | { status: "missing" }
  | { status: "ok"; rows: DownloadRow[]; truncated: boolean };
