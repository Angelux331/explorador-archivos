import type { Entry } from "./types";

export type FileCategory =
  | "folder"
  | "text"
  | "document"
  | "pdf"
  | "spreadsheet"
  | "presentation"
  | "image"
  | "audio"
  | "video"
  | "archive"
  | "code"
  | "executable"
  | "generic";

interface TypeInfo {
  category: FileCategory;
  description: string;
}

// Descripciones propias. Las de Windows salen del registro y las de Linux de
// shared-mime-info; leerlas del sistema es trabajo de una fase posterior.
const TYPES: Record<string, TypeInfo> = {
  txt: { category: "text", description: "Documento de texto" },
  md: { category: "text", description: "Documento Markdown" },
  log: { category: "text", description: "Archivo de registro" },
  pdf: { category: "pdf", description: "Documento PDF" },
  doc: { category: "document", description: "Documento de Word" },
  docx: { category: "document", description: "Documento de Word" },
  odt: { category: "document", description: "Documento de texto OpenDocument" },
  rtf: { category: "document", description: "Documento RTF" },
  xls: { category: "spreadsheet", description: "Hoja de cálculo de Excel" },
  xlsx: { category: "spreadsheet", description: "Hoja de cálculo de Excel" },
  ods: { category: "spreadsheet", description: "Hoja de cálculo OpenDocument" },
  csv: { category: "spreadsheet", description: "Valores separados por comas" },
  ppt: { category: "presentation", description: "Presentación de PowerPoint" },
  pptx: { category: "presentation", description: "Presentación de PowerPoint" },
  odp: { category: "presentation", description: "Presentación OpenDocument" },
  jpg: { category: "image", description: "Imagen JPEG" },
  jpeg: { category: "image", description: "Imagen JPEG" },
  png: { category: "image", description: "Imagen PNG" },
  gif: { category: "image", description: "Imagen GIF" },
  webp: { category: "image", description: "Imagen WebP" },
  svg: { category: "image", description: "Imagen SVG" },
  bmp: { category: "image", description: "Imagen de mapa de bits" },
  ico: { category: "image", description: "Icono" },
  mp3: { category: "audio", description: "Audio MP3" },
  wav: { category: "audio", description: "Audio WAV" },
  flac: { category: "audio", description: "Audio FLAC" },
  ogg: { category: "audio", description: "Audio Ogg" },
  m4a: { category: "audio", description: "Audio MPEG-4" },
  mp4: { category: "video", description: "Vídeo MP4" },
  mkv: { category: "video", description: "Vídeo Matroska" },
  avi: { category: "video", description: "Vídeo AVI" },
  mov: { category: "video", description: "Vídeo QuickTime" },
  webm: { category: "video", description: "Vídeo WebM" },
  zip: { category: "archive", description: "Archivo comprimido ZIP" },
  rar: { category: "archive", description: "Archivo comprimido RAR" },
  "7z": { category: "archive", description: "Archivo comprimido 7-Zip" },
  gz: { category: "archive", description: "Archivo comprimido GZIP" },
  tar: { category: "archive", description: "Archivo TAR" },
  xz: { category: "archive", description: "Archivo comprimido XZ" },
  exe: { category: "executable", description: "Aplicación" },
  msi: { category: "executable", description: "Paquete de Windows Installer" },
  appimage: { category: "executable", description: "Aplicación AppImage" },
  deb: { category: "executable", description: "Paquete Debian" },
  sh: { category: "code", description: "Script de shell" },
  html: { category: "code", description: "Documento HTML" },
  htm: { category: "code", description: "Documento HTML" },
  css: { category: "code", description: "Hoja de estilos CSS" },
  js: { category: "code", description: "Archivo JavaScript" },
  jsx: { category: "code", description: "Archivo JavaScript (JSX)" },
  ts: { category: "code", description: "Archivo TypeScript" },
  tsx: { category: "code", description: "Archivo TypeScript (TSX)" },
  json: { category: "code", description: "Archivo JSON" },
  py: { category: "code", description: "Archivo de Python" },
  java: { category: "code", description: "Archivo de Java" },
  rs: { category: "code", description: "Archivo de Rust" },
  c: { category: "code", description: "Archivo de C" },
  cpp: { category: "code", description: "Archivo de C++" },
  sql: { category: "code", description: "Archivo SQL" },
  xml: { category: "code", description: "Documento XML" },
  yml: { category: "code", description: "Archivo YAML" },
  yaml: { category: "code", description: "Archivo YAML" },
};

export function typeInfo(entry: Pick<Entry, "isDir" | "extension">): TypeInfo {
  if (entry.isDir) return { category: "folder", description: "Carpeta de archivos" };
  const ext = entry.extension;
  if (!ext) return { category: "generic", description: "Archivo" };
  return TYPES[ext] ?? { category: "generic", description: `Archivo ${ext.toUpperCase()}` };
}
