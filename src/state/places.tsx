import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { api, errorMessage } from "../lib/api";
import { baseName, HOME, parseArchiveLocation, THIS_PC, type Location } from "../lib/locations";
import type { Drive, KnownFolder, KnownFolderId, PlatformInfo } from "../lib/types";

export const KNOWN_FOLDER_LABELS: Record<KnownFolderId, string> = {
  home: "Carpeta personal",
  desktop: "Escritorio",
  downloads: "Descargas",
  documents: "Documentos",
  pictures: "Imágenes",
  music: "Música",
  videos: "Vídeos",
};

interface PlacesValue {
  platform: PlatformInfo | null;
  knownFolders: KnownFolder[];
  drives: Drive[];
  error: string | null;
  refreshDrives: () => void;
  /** Nombre visible de una ubicación: pestañas, título de ventana, breadcrumbs. */
  labelFor: (location: Location) => string;
}

const PlacesContext = createContext<PlacesValue | null>(null);

function normalize(path: string) {
  return path.replace(/[\\/]+$/, "") || path;
}

export function PlacesProvider({ children }: { children: ReactNode }) {
  const [platform, setPlatform] = useState<PlatformInfo | null>(null);
  const [knownFolders, setKnownFolders] = useState<KnownFolder[]>([]);
  const [drives, setDrives] = useState<Drive[]>([]);
  const [error, setError] = useState<string | null>(null);

  const refreshDrives = useCallback(() => {
    api.listDrives().then(setDrives, (e) => setError(errorMessage(e)));
  }, []);

  useEffect(() => {
    api.platformInfo().then(setPlatform, (e) => setError(errorMessage(e)));
    api.knownFolders().then(setKnownFolders, (e) => setError(errorMessage(e)));
    refreshDrives();
  }, [refreshDrives]);

  const labelFor = useCallback(
    (location: Location) => {
      if (location === HOME) return "Inicio";
      if (location === THIS_PC) return "Este equipo";
      const archive = parseArchiveLocation(location);
      if (archive) return archive.inner ? baseName(archive.inner) : baseName(archive.archive);
      const target = normalize(location);
      const folder = knownFolders.find((f) => normalize(f.path) === target);
      if (folder) return folder.id === "home" ? folder.folderName : KNOWN_FOLDER_LABELS[folder.id];
      const drive = drives.find((d) => normalize(d.mountPoint) === target);
      if (drive) return drive.label;
      if (target === "/") return "Sistema de archivos";
      return baseName(location);
    },
    [knownFolders, drives],
  );

  const value = useMemo(
    () => ({ platform, knownFolders, drives, error, refreshDrives, labelFor }),
    [platform, knownFolders, drives, error, refreshDrives, labelFor],
  );

  return <PlacesContext.Provider value={value}>{children}</PlacesContext.Provider>;
}

export function usePlaces(): PlacesValue {
  const value = useContext(PlacesContext);
  if (!value) throw new Error("usePlaces debe usarse dentro de <PlacesProvider>");
  return value;
}
