import { useId } from "react";
import { typeInfo, type FileCategory } from "../lib/fileTypes";

const BADGE_COLORS: Record<Exclude<FileCategory, "folder">, string> = {
  text: "#5f6b7a",
  document: "#185abd",
  pdf: "#c8102e",
  spreadsheet: "#107c41",
  presentation: "#c43e1c",
  image: "#00838f",
  audio: "#c2185b",
  video: "#6b4fbb",
  archive: "#a57c00",
  code: "#0063b1",
  executable: "#3e4a56",
  generic: "#737373",
};

interface FileIconProps {
  isDir: boolean;
  extension?: string | null;
  isSymlink?: boolean;
  size?: number;
  /** Carpetas: lo que se asoma por dentro, como en Windows 11 (miniaturas o una hoja). */
  preview?: { thumbnails: string[]; hasFiles: boolean } | null;
}

const FOLDER_BACK =
  "M2 7.5A2.5 2.5 0 0 1 4.5 5h7.09a2.5 2.5 0 0 1 1.77.73L15.12 7.5H27.5A2.5 2.5 0 0 1 30 10v15.5a2.5 2.5 0 0 1-2.5 2.5h-23A2.5 2.5 0 0 1 2 25.5z";
const FOLDER_FRONT =
  "M2 12A2.5 2.5 0 0 1 4.5 9.5h23A2.5 2.5 0 0 1 30 12v13.5a2.5 2.5 0 0 1-2.5 2.5h-23A2.5 2.5 0 0 1 2 25.5z";
/** Con contenido la solapa delantera baja para dejar ver lo que hay dentro. */
const FOLDER_FRONT_OPEN =
  "M2 18A2.5 2.5 0 0 1 4.5 15.5h23A2.5 2.5 0 0 1 30 18v7.5a2.5 2.5 0 0 1-2.5 2.5h-23A2.5 2.5 0 0 1 2 25.5z";

/** Hueco de cada «hoja» dentro de la carpeta: la de delante, recta; la de detrás, algo girada. */
const SHEET = { x: 5, y: 4.5, w: 22, h: 16 };

/** Iconos propios dibujados en SVG: carpeta amarilla y hoja con franja de color por tipo. */
export function FileIcon({ isDir, extension = null, isSymlink = false, size = 20, preview = null }: FileIconProps) {
  const id = useId();
  const showLabel = size >= 40 && !isDir && extension;
  const category = typeInfo({ isDir, extension }).category;
  const thumbs = preview?.thumbnails ?? [];
  const open = isDir && (thumbs.length > 0 || preview?.hasFiles === true);

  const sheet = (key: string, href: string | null, tilt: number) => (
    <g key={key} className="folder-sheet" transform={tilt ? `rotate(${tilt} 16 ${SHEET.y + SHEET.h})` : undefined}>
      <rect x={SHEET.x - 0.6} y={SHEET.y - 0.6} width={SHEET.w + 1.2} height={SHEET.h + 1.2} rx="1.2" fill="#fff" />
      {href ? (
        <image
          href={href}
          x={SHEET.x}
          y={SHEET.y}
          width={SHEET.w}
          height={SHEET.h}
          preserveAspectRatio="xMidYMid slice"
          clipPath={`url(#${id}-sheet)`}
        />
      ) : (
        // Sin miniaturas: una hoja con renglones, como un documento.
        <g stroke="#C5CAD1" strokeWidth="0.9" strokeLinecap="round">
          <path d={`M${SHEET.x + 3} ${SHEET.y + 3}h${SHEET.w - 6}`} />
          <path d={`M${SHEET.x + 3} ${SHEET.y + 5.5}h${SHEET.w - 6}`} />
          <path d={`M${SHEET.x + 3} ${SHEET.y + 8}h${SHEET.w - 10}`} />
        </g>
      )}
    </g>
  );

  return (
    <svg className="file-icon" width={size} height={size} viewBox="0 0 32 32" aria-hidden focusable="false">
      {isDir ? (
        <>
          <defs>
            <linearGradient id={`${id}-front`} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0" stopColor="#FFD86B" />
              <stop offset="1" stopColor="#FFBF2F" />
            </linearGradient>
            {open && (
              <clipPath id={`${id}-sheet`}>
                <rect x={SHEET.x} y={SHEET.y} width={SHEET.w} height={SHEET.h} rx="0.8" />
              </clipPath>
            )}
          </defs>
          <path d={FOLDER_BACK} fill="#E3A21A" />
          {open && (
            <g className="folder-contents">
              {thumbs.length > 1 && sheet("detras", thumbs[1], -7)}
              {sheet("delante", thumbs[0] ?? null, thumbs.length > 1 ? 3 : 0)}
            </g>
          )}
          <path d={open ? FOLDER_FRONT_OPEN : FOLDER_FRONT} fill={`url(#${id}-front)`} />
          {/* Canto de luz en la solapa, para que se lea delante del contenido. */}
          {open && <path d="M4.5 16h23" stroke="#FFE7A3" strokeWidth="0.8" strokeLinecap="round" />}
        </>
      ) : (
        <>
          <path
            d="M7.5 2.5h11.38c.4 0 .78.16 1.06.44l6.12 6.12c.28.28.44.66.44 1.06V28a1.5 1.5 0 0 1-1.5 1.5h-17.5A1.5 1.5 0 0 1 6 28V4a1.5 1.5 0 0 1 1.5-1.5z"
            fill="#FCFCFC"
            stroke="#9AA0A6"
          />
          <path d="M19 2.75V8.5A1.5 1.5 0 0 0 20.5 10h5.75" fill="none" stroke="#9AA0A6" />
          <rect x="3" y="16.5" width="17" height="9" rx="1.5" fill={BADGE_COLORS[category as Exclude<FileCategory, "folder">]} />
          {showLabel && (
            <text x="11.5" y="23.1" textAnchor="middle" fontSize="5.6" fontWeight="700" fill="#fff" fontFamily="inherit">
              {extension.slice(0, 4).toUpperCase()}
            </text>
          )}
        </>
      )}
      {isSymlink && (
        <g>
          <rect x="1" y="20.5" width="10" height="10" rx="2" fill="#fff" stroke="#9AA0A6" />
          <path d="M3.8 27.7l4.4-4.4M5.3 23.3h2.9v2.9" fill="none" stroke="#0063b1" strokeWidth="1.3" strokeLinecap="round" />
        </g>
      )}
    </svg>
  );
}
