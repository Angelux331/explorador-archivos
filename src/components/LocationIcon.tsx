import {
  ArrowDownload20Regular,
  Desktop20Regular,
  Document20Regular,
  HardDrive20Regular,
  Home20Regular,
  Image20Regular,
  MusicNote220Regular,
  Person20Regular,
  UsbStick20Regular,
  Video20Regular,
} from "@fluentui/react-icons";
import type { ReactElement } from "react";
import { HOME, parseArchiveLocation, THIS_PC, type Location } from "../lib/locations";
import type { KnownFolderId } from "../lib/types";
import { usePlaces } from "../state/places";
import { FileIcon } from "./FileIcon";

export const KNOWN_FOLDER_ICONS: Record<KnownFolderId, ReactElement> = {
  home: <Person20Regular />,
  desktop: <Desktop20Regular />,
  downloads: <ArrowDownload20Regular />,
  documents: <Document20Regular />,
  pictures: <Image20Regular />,
  music: <MusicNote220Regular />,
  videos: <Video20Regular />,
};

function trim(path: string) {
  return path.replace(/[\\/]+$/, "") || path;
}

/** Icono pequeño de una ubicación para pestañas y barra de direcciones. */
export function LocationIcon({ location }: { location: Location }) {
  const { knownFolders, drives } = usePlaces();
  if (location === HOME) return <Home20Regular className="glyph" />;
  if (location === THIS_PC) return <Desktop20Regular className="glyph" />;
  const archive = parseArchiveLocation(location);
  if (archive && !archive.inner) {
    return <FileIcon isDir={false} extension={archive.archive.split(".").pop()?.toLowerCase() ?? "zip"} size={16} />;
  }
  if (archive) return <FileIcon isDir size={16} />;
  const target = trim(location);
  const folder = knownFolders.find((f) => trim(f.path) === target);
  if (folder) return <span className="glyph">{KNOWN_FOLDER_ICONS[folder.id]}</span>;
  const drive = drives.find((d) => trim(d.mountPoint) === target);
  if (drive) return drive.removable ? <UsbStick20Regular className="glyph" /> : <HardDrive20Regular className="glyph" />;
  return <FileIcon isDir size={16} />;
}
