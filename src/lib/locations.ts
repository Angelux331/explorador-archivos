// Una ubicación es una ruta real o una de las vistas especiales del explorador.
// Se guarda como texto para que el historial sea fácil de serializar.

export const HOME = "shell:home";
export const THIS_PC = "shell:this-pc";

export type Location = string;

export function isVirtual(location: Location): boolean {
  return location.startsWith("shell:");
}

/** Último tramo de una ruta, con `/` o `\` como separador. */
export function baseName(path: string): string {
  const parts = path.split(/[\\/]+/).filter(Boolean);
  if (parts.length === 0) return path;
  return parts[parts.length - 1];
}

/**
 * Carpeta superior calculada en el cliente, para poder subir aunque la carpeta
 * actual no se haya podido leer. Devuelve null en la raíz (`/`, `C:\`).
 */
export function parentPath(path: string): string | null {
  const trimmed = path.replace(/[\\/]+$/, "");
  const cut = Math.max(trimmed.lastIndexOf("/"), trimmed.lastIndexOf("\\"));
  if (cut < 0) return null;
  const parent = trimmed.slice(0, cut);
  if (parent === "") return "/";
  if (/^[A-Za-z]:$/.test(parent)) return `${parent}\\`;
  return parent;
}

// --- archivos comprimidos ----------------------------------------------------
// Dentro de un ZIP o RAR la ubicación es `archive:<ruta del comprimido>::<ruta interior>`.

export const ARCHIVE_PREFIX = "archive:";
const ARCHIVE_SEPARATOR = "::";
const ARCHIVE_EXTENSIONS = new Set(["zip", "rar", "cbz", "cbr"]);

export function isArchiveLocation(location: Location): boolean {
  return location.startsWith(ARCHIVE_PREFIX);
}

/** ¿Es un archivo comprimido que el explorador sabe abrir como carpeta? */
export function isArchiveFile(entry: { isDir: boolean; extension: string | null; path: string }): boolean {
  return !entry.isDir && !!entry.extension && ARCHIVE_EXTENSIONS.has(entry.extension) && !isArchiveLocation(entry.path);
}

export function archiveRoot(archivePath: string, inner = ""): Location {
  return `${ARCHIVE_PREFIX}${archivePath}${ARCHIVE_SEPARATOR}${inner}`;
}

export function parseArchiveLocation(location: Location): { archive: string; inner: string } | null {
  if (!isArchiveLocation(location)) return null;
  const rest = location.slice(ARCHIVE_PREFIX.length);
  let from = 0;
  for (;;) {
    const at = rest.indexOf(ARCHIVE_SEPARATOR, from);
    if (at < 0) return null;
    const archive = rest.slice(0, at);
    const ext = archive.split(".").pop()?.toLowerCase() ?? "";
    if (ARCHIVE_EXTENSIONS.has(ext)) return { archive, inner: rest.slice(at + ARCHIVE_SEPARATOR.length) };
    from = at + ARCHIVE_SEPARATOR.length;
  }
}

/** Ruta interior limpia, sin «.» ni «..», separada con «/». */
export function normalizeInner(raw: string): string {
  return raw
    .split(/[\\/]+/)
    .filter((part) => part && part !== "." && part !== "..")
    .join("/");
}

/** Ruta legible para la barra de direcciones y «Copiar como ruta». */
export function displayPath(location: Location): string {
  const parsed = parseArchiveLocation(location);
  if (!parsed) return location;
  if (!parsed.inner) return parsed.archive;
  const sep = parsed.archive.includes("\\") ? "\\" : "/";
  return parsed.archive + sep + parsed.inner.split("/").join(sep);
}

/** Carpeta superior también dentro de un comprimido. */
export function parentLocation(location: Location): Location | null {
  const parsed = parseArchiveLocation(location);
  if (!parsed) return parentPath(location);
  if (!parsed.inner) return parentPath(parsed.archive);
  const cut = parsed.inner.lastIndexOf("/");
  return archiveRoot(parsed.archive, cut < 0 ? "" : parsed.inner.slice(0, cut));
}

/** «C:\\datos\\fotos.zip\\2024» → la ubicación dentro del comprimido, si la ruta lo nombra. */
export function splitArchivePath(text: string): { archive: string; inner: string } | null {
  const match = text.trim().match(/^(.*?\.(?:zip|rar|cbz|cbr))(?:[\\/](.*))?$/i);
  return match ? { archive: match[1], inner: normalizeInner(match[2] ?? "") } : null;
}

/** Traduce lo que se escribe en la barra de direcciones a una vista especial. */
export function virtualFromInput(input: string): Location | null {
  const text = input.trim().toLowerCase();
  if (text === "inicio" || text === "home") return HOME;
  if (text === "este equipo" || text === "this pc") return THIS_PC;
  return null;
}
