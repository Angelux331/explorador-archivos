import { api, assetUrl } from "./api";
import type { Entry } from "./types";

// Tipos para los que merece la pena pedir miniatura. El backend decide si de
// verdad puede generarla (Shell de Windows o generadores instalados en Linux).
const THUMBNAIL_EXTENSIONS = new Set([
  "jpg", "jpeg", "jfif", "png", "gif", "webp", "bmp", "ico", "svg", "heic", "heif", "avif", "tif", "tiff", "jxl",
  "psd", "raw", "cr2", "nef", "arw", "dng",
  "mp4", "mkv", "webm", "avi", "mov", "m4v", "wmv", "mpg", "mpeg", "3gp", "ogv", "ts", "flv",
  "mp3", "flac", "m4a", "ogg", "opus", "wma",
  "pdf", "cbz", "cbr", "epub", "djvu", "xps",
  "docx", "xlsx", "pptx", "odt", "ods", "odp",
  "ttf", "otf", "woff",
  "blend", "stl", "3mf",
]);

// Archivos que llevan su propio icono: programas, accesos directos e
// instaladores (Windows) y lanzadores .desktop (Linux).
const OWN_ICON_EXTENSIONS = new Set(["exe", "scr", "cpl", "lnk", "url", "msi", "appref-ms", "desktop"]);

type ThumbEntry = Pick<Entry, "isDir" | "extension" | "size" | "path">;

/** ¿Se muestra su icono propio en lugar del del tipo (también en la vista Detalles)? */
export function hasOwnIcon(entry: ThumbEntry): boolean {
  if (entry.path.startsWith("archive:")) return false;
  return !entry.isDir && entry.size !== 0 && !!entry.extension && OWN_ICON_EXTENSIONS.has(entry.extension);
}

export function mayHaveThumbnail(entry: ThumbEntry): boolean {
  if (entry.path.startsWith("archive:")) return false; // Dentro de un comprimido no hay miniaturas.
  if (entry.isDir || entry.size === 0 || !entry.extension) return false;
  return THUMBNAIL_EXTENSIONS.has(entry.extension) || OWN_ICON_EXTENSIONS.has(entry.extension);
}

// Pocas peticiones a la vez: generar miniaturas de vídeo o PDF cuesta CPU y
// una carpeta grande no debe saturar el equipo.
const MAX_IN_FLIGHT = 3;
/** Un «no hay miniatura» se olvida pasado este tiempo, por si era pasajero
 *  (archivo a medio copiar, generador ocupado…). El backend recuerda los
 *  fallos de verdad, así que volver a preguntar es barato. */
const FORGET_MISS_MS = 20_000;

interface Task {
  wanted: () => boolean;
  start: () => void;
  skip: () => void;
}

let inFlight = 0;
const waiting: Task[] = [];

function pump() {
  while (inFlight < MAX_IN_FLIGHT && waiting.length > 0) {
    const task = waiting.shift()!;
    // Si el elemento ya no está a la vista (se ha desplazado o cambiado de
    // carpeta) se descarta: no hace esperar a los que sí se ven.
    if (task.wanted()) task.start();
    else task.skip();
  }
}

const SKIPPED = Symbol("skipped");

function schedule<T>(wanted: () => boolean, job: () => Promise<T>, failed: T): Promise<T | typeof SKIPPED> {
  return new Promise((resolve) => {
    waiting.push({
      wanted,
      start: () => {
        inFlight += 1;
        job()
          .then(resolve, () => resolve(failed))
          .finally(() => {
            inFlight -= 1;
            pump();
          });
      },
      skip: () => resolve(SKIPPED),
    });
    pump();
  });
}

/**
 * Peticiones en cola con caché: la misma clave se pide una vez aunque la
 * quieran varios; si nadie la quiere ya cuando le toca, se descarta y se
 * olvida; un resultado vacío se olvida al rato por si era pasajero.
 */
function queuedCache<T>(empty: T, isMiss: (value: T) => boolean) {
  const cache = new Map<string, Promise<T>>();
  /** Quién espera cada petición todavía en cola: basta con que uno la quiera. */
  const wanters = new Map<string, Set<() => boolean>>();
  return {
    load(key: string, wanted: () => boolean, job: () => Promise<T>): Promise<T> {
      let pending = cache.get(key);
      wanters.get(key)?.add(wanted);
      if (!pending) {
        const wants = new Set([wanted]);
        wanters.set(key, wants);
        const anyone = () => [...wants].some((w) => w());
        pending = schedule(anyone, () => {
          wanters.delete(key);
          return job();
        }, empty).then((result) => {
          wanters.delete(key);
          if (result === SKIPPED) {
            cache.delete(key);
            return empty;
          }
          if (isMiss(result)) window.setTimeout(() => cache.delete(key), FORGET_MISS_MS);
          return result;
        });
        cache.set(key, pending);
      }
      return pending;
    },
    forget(key: string) {
      cache.delete(key);
    },
  };
}

const keyOf = (entry: Pick<Entry, "path" | "modified">) => `${entry.path}\u0000${entry.modified ?? 0}`;

const thumbnails = queuedCache<string | null>(null, (v) => v === null);

/**
 * URL de la miniatura (o del icono propio) o null. Se recuerda por ruta y
 * fecha de modificación; `wanted` dice si quien la pidió aún la necesita.
 */
export function loadThumbnail(entry: Pick<Entry, "path" | "modified">, wanted: () => boolean = () => true): Promise<string | null> {
  return thumbnails.load(keyOf(entry), wanted, () => api.thumbnail(entry.path).then((file) => (file ? assetUrl(file) : null)));
}

/** La imagen no se pudo cargar: la próxima vez se vuelve a pedir. */
export function forgetThumbnail(entry: Pick<Entry, "path" | "modified">) {
  thumbnails.forget(keyOf(entry));
}

// --- vista previa de carpetas (Windows 11) ------------------------------------

export interface FolderPreview {
  /** URLs de hasta dos miniaturas de lo que hay dentro. */
  thumbnails: string[];
  /** Tiene archivos: aunque no haya miniaturas se asoma una hoja. */
  hasFiles: boolean;
}

const EMPTY_PREVIEW: FolderPreview = { thumbnails: [], hasFiles: false };
const previews = queuedCache<FolderPreview>(EMPTY_PREVIEW, (v) => !v.hasFiles && v.thumbnails.length === 0);

/** ¿Se dibuja la carpeta con lo que contiene? Solo carpetas reales, a partir de los iconos medianos. */
export function mayHaveFolderPreview(entry: Pick<Entry, "isDir" | "path">, size: number): boolean {
  return entry.isDir && size >= 40 && !entry.path.startsWith("archive:");
}

/** Lo que se asoma por la carpeta. Se recuerda por ruta y fecha de modificación (cambia al añadir o quitar archivos). */
export function loadFolderPreview(entry: Pick<Entry, "path" | "modified">, wanted: () => boolean = () => true): Promise<FolderPreview> {
  return previews.load(keyOf(entry), wanted, () =>
    api.folderPreview(entry.path).then((p) => ({ hasFiles: p.hasFiles, thumbnails: p.thumbnails.map(assetUrl) })),
  );
}