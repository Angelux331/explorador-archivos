// Tipos que devuelve el backend (src-tauri/src). Mantener sincronizados con los
// `#[derive(Serialize)]` de Rust, que usan camelCase.

export interface Entry {
  name: string;
  path: string;
  isDir: boolean;
  isSymlink: boolean;
  /** Bytes; null en carpetas. */
  size: number | null;
  /** Milisegundos desde 1970; null si el sistema de archivos no lo guarda. */
  modified: number | null;
  created: number | null;
  accessed: number | null;
  /** Minúsculas y sin punto; null en carpetas. */
  extension: string | null;
  hidden: boolean;
  readonly: boolean;
}

export interface PathSegment {
  name: string;
  path: string;
}

export interface DirListing {
  path: string;
  parent: string | null;
  segments: PathSegment[];
  entries: Entry[];
  unreadable: number;
}

export type KnownFolderId =
  | "home"
  | "desktop"
  | "downloads"
  | "documents"
  | "pictures"
  | "music"
  | "videos";

export interface KnownFolder {
  id: KnownFolderId;
  path: string;
  folderName: string;
}

export interface Drive {
  label: string;
  mountPoint: string;
  fileSystem: string;
  kind: "ssd" | "hdd" | "removable" | "unknown";
  removable: boolean;
  readOnly: boolean;
  totalBytes: number;
  availableBytes: number;
}

export interface PlatformInfo {
  os: "windows" | "linux" | "macos" | string;
  separator: string;
}

export interface ResolvedPath {
  path: string;
  isDir: boolean;
}

export interface AppError {
  kind:
    | "notFound"
    | "permissionDenied"
    | "notADirectory"
    | "invalidPath"
    | "invalidName"
    | "alreadyExists"
    | "io"
    | "noRuntime";
  message: string;
}

export type TransferMode = "copy" | "move" | "extract" | "compress";
export type ConflictPolicy = "keepBoth" | "replace" | "skip";

export interface TransferRequest {
  sources: string[];
  destination: string;
  mode: TransferMode;
  conflict: ConflictPolicy;
}

export interface ExtractRequest {
  /** Ruta del archivo comprimido. */
  archive: string;
  /** Ubicaciones `archive:` elegidas; null = todo el comprimido. */
  items: string[] | null;
  /** Carpeta de destino; null = carpeta nueva junto al comprimido. */
  destination: string | null;
  conflict: ConflictPolicy;
}

export interface CompressRequest {
  sources: string[];
  /** Carpeta donde se crea el comprimido. */
  destination: string;
  /** Nombre sin extensión. */
  name: string;
  format: "zip" | "rar" | "7z";
}

export interface AppInfo {
  id: string;
  name: string;
  icon: string | null;
  isDefault: boolean;
}

export interface ShareTarget {
  id: string;
  label: string;
}

export interface Compressor {
  /** "file-roller" abre el diálogo del Gestor de archivadores (más formatos). */
  id: "zip" | "rar" | "7z" | "file-roller";
  label: string;
  available: boolean;
  hint: string | null;
}

/** Lo que este equipo permite hacer desde el menú contextual. */
export interface Capabilities {
  /** WinRAR en Windows o las herramientas de RARLAB (rar/unrar) en Linux. */
  winrar: { installed: boolean; compress: boolean; label: string };
  openWith: boolean;
  /** «Elegir otra aplicación…» abre el diálogo del sistema (Windows). */
  nativeOpenWith: boolean;
  /** Windows: botón para abrir también su propia ventana de Propiedades. */
  nativeProperties: boolean;
  wallpaper: boolean;
  shareTargets: ShareTarget[];
  compressors: Compressor[];
}

export interface ItemDetails {
  name: string;
  isDir: boolean;
  isSymlink: boolean;
  linkTarget: string | null;
  created: number | null;
  modified: number | null;
  accessed: number | null;
  readonly: boolean;
  hidden: boolean;
  permissions: string | null;
  owner: string | null;
  group: string | null;
  inArchive: boolean;
}

export interface Properties {
  items: number;
  files: number;
  folders: number;
  totalBytes: number;
  complete: boolean;
  location: string | null;
  single: ItemDetails | null;
}

export interface TransferProgress {
  jobId: number;
  totalItems: number;
  doneItems: number;
  totalBytes: number;
  doneBytes: number;
  current: string | null;
  /** false mientras el backend recorre el origen para contar. */
  counted: boolean;
}

export interface TransferOutcome {
  jobId: number;
  mode: TransferMode;
  destination: string;
  /** Rutas finales de los elementos de primer nivel. */
  created: string[];
  skipped: number;
  cancelled: boolean;
  error: AppError | null;
}
