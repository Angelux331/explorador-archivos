import { convertFileSrc, invoke, isTauri } from "@tauri-apps/api/core";
import type { SortOrder } from "./sorting";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppError,
  AppInfo,
  Capabilities,
  CompressRequest,
  Properties,
  DirListing,
  Drive,
  KnownFolder,
  PlatformInfo,
  ExtractRequest,
  ResolvedPath,
  TransferOutcome,
  TransferProgress,
  TransferRequest,
} from "./types";

/** false cuando la interfaz se abre en un navegador normal (p. ej. `npm run dev`). */
export const runtimeAvailable = isTauri();

const NO_RUNTIME: AppError = {
  kind: "noRuntime",
  message:
    "La interfaz se está ejecutando fuera de Tauri y no tiene acceso al sistema de archivos. Ábrela con «npm run tauri dev».",
};

function toAppError(raw: unknown): AppError {
  if (raw && typeof raw === "object" && "message" in raw && "kind" in raw) {
    return raw as AppError;
  }
  return { kind: "io", message: String(raw) };
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!runtimeAvailable) throw NO_RUNTIME;
  try {
    return await invoke<T>(command, args);
  } catch (raw) {
    throw toAppError(raw);
  }
}

export function errorMessage(error: unknown): string {
  return toAppError(error).message;
}

export const api = {
  platformInfo: () => call<PlatformInfo>("platform_info"),
  /** Color de acento del sistema (#rrggbb) o null: Windows (DWM) o el escritorio de Linux. */
  systemAccent: () => call<string | null>("system_accent"),
  listDir: (path: string) => call<DirListing>("list_dir", { path }),
  /** Vigila la carpeta abierta (o deja de vigilar con null): avisa con onFolderChanged / onFolderGone. */
  watchFolder: (path: string | null) => call<void>("watch_folder", { path }),
  /** Arrastre del sistema con estos archivos (el botón sigue pulsado). */
  startDrag: (paths: string[]) => call<void>("start_drag", { paths }),
  /** Al soltar en `destination`: mover o copiar, según Ctrl/Mayús y la unidad. */
  dropMode: (sources: string[], destination: string) => call<"copy" | "move">("drop_mode", { sources, destination }),
  resolvePath: (input: string) => call<ResolvedPath>("resolve_path", { input }),
  knownFolders: () => call<KnownFolder[]>("known_folders"),
  listDrives: () => call<Drive[]>("list_drives"),
  /** `sort`: el orden de la vista, para que el visor de Windows pase al archivo siguiente en ese orden. */
  openItem: (path: string, sort?: SortOrder) => call<void>("open_item", { path, sort: sort ?? null }),

  createFolder: (parent: string, name?: string) => call<string>("create_folder", { parent, name: name ?? null }),
  createTextFile: (parent: string, name?: string) => call<string>("create_text_file", { parent, name: name ?? null }),
  renameItem: (path: string, newName: string) => call<string>("rename_item", { path, newName }),
  trashItems: (paths: string[]) => call<void>("trash_items", { paths }),
  deleteItems: (paths: string[]) => call<void>("delete_items", { paths }),
  checkConflicts: (sources: string[], destination: string) =>
    call<string[]>("check_conflicts", { sources, destination }),
  startTransfer: (request: TransferRequest) => call<number>("start_transfer", { request }),
  cancelTransfer: (jobId: number) => call<void>("cancel_transfer", { jobId }),
  thumbnail: (path: string) => call<string | null>("thumbnail", { path }),
  /** Miniaturas (rutas en disco) de lo que hay dentro de una carpeta, para su icono. */
  folderPreview: (path: string) => call<{ thumbnails: string[]; hasFiles: boolean }>("folder_preview", { path }),

  listArchive: (location: string) => call<DirListing>("list_archive", { location }),
  startExtract: (request: ExtractRequest) => call<number>("start_extract", { request }),
  openArchiveItem: (location: string) => call<void>("open_archive_item", { location }),

  capabilities: () => call<Capabilities>("capabilities"),
  openWithApps: (paths: string[]) => call<AppInfo[]>("open_with_apps", { paths }),
  openWith: (appId: string, paths: string[]) => call<void>("open_with", { appId, paths }),
  /** Windows: el diálogo del sistema «¿Cómo quieres abrir este archivo?». */
  openWithDialog: (path: string) => call<void>("open_with_dialog", { path }),
  /** Copiar o cortar también al portapapeles del sistema (otras aplicaciones pueden pegarlo). */
  writeFileClipboard: (paths: string[], cut: boolean) => call<void>("write_file_clipboard", { paths, cut }),
  /** Archivos del portapapeles del sistema, de esta u otra aplicación. */
  readFileClipboard: () => call<{ paths: string[]; cut: boolean } | null>("read_file_clipboard"),
  /** Tras pegar lo cortado: vacía el portapapeles si aún tiene esos archivos. */
  clearFileClipboardIf: (paths: string[]) => call<void>("clear_file_clipboard_if", { paths }),
  shareItems: (target: string, paths: string[]) => call<void>("share_items", { target, paths }),
  setWallpaper: (path: string) => call<void>("set_wallpaper", { path }),
  /** Abre la terminal del sistema en esa carpeta (Windows Terminal/PowerShell/cmd o la de Linux). */
  openTerminal: (path: string) => call<void>("open_terminal", { path }),
  rotateImages: (paths: string[], clockwise: boolean) => call<void>("rotate_images", { paths, clockwise }),
  itemProperties: (paths: string[]) => call<Properties>("item_properties", { paths }),
  /** Windows: su ventana de Propiedades (General, Seguridad, Detalles…). */
  nativeProperties: (paths: string[]) => call<void>("native_properties", { paths }),
  startCompress: (request: CompressRequest) => call<number>("start_compress", { request }),
  allApps: () => call<AppInfo[]>("all_apps"),
  setDefaultApp: (appId: string, path: string) => call<void>("set_default_app", { appId, path }),
  compressWithApp: (paths: string[], destination: string) => call<void>("compress_with_app", { paths, destination }),
  openWithProgram: (program: string, paths: string[]) => call<void>("open_with_program", { program, paths }),
};

/** La carpeta vigilada ya no existe (se borró, se movió o se desconectó la unidad). */
export function onFolderGone(handler: (path: string) => void): Promise<UnlistenFn> {
  if (!runtimeAvailable) return Promise.resolve(() => {});
  return listen<string>("folder-gone", (e) => handler(e.payload));
}

/** Una carpeta cambió por una aplicación externa: el visor, el Explorador de Windows, el Gestor de archivadores… */
export function onFolderChanged(handler: (path: string) => void): Promise<UnlistenFn> {
  if (!runtimeAvailable) return Promise.resolve(() => {});
  return listen<string>("folder-changed", (e) => handler(e.payload));
}

/** URL que el webview puede cargar para un archivo de la caché de miniaturas. */
export function assetUrl(path: string): string {
  return convertFileSrc(path);
}

export function onTransferProgress(handler: (p: TransferProgress) => void): Promise<UnlistenFn> {
  if (!runtimeAvailable) return Promise.resolve(() => {});
  return listen<TransferProgress>("transfer-progress", (e) => handler(e.payload));
}

export function onTransferDone(handler: (o: TransferOutcome) => void): Promise<UnlistenFn> {
  if (!runtimeAvailable) return Promise.resolve(() => {});
  return listen<TransferOutcome>("transfer-done", (e) => handler(e.payload));
}
