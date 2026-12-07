import {
  ArrowDownload24Filled,
  Desktop24Filled,
  Document24Filled,
  Image24Filled,
  MusicNote224Filled,
  Person24Filled,
  Video24Filled,
} from "@fluentui/react-icons";
import type { CSSProperties, ReactElement } from "react";
import { FileIcon } from "../components/FileIcon";
import { useMenu } from "../components/Menu";
import { displayPath, parentLocation, type Location } from "../lib/locations";
import { useFavorites, type Favorite } from "../state/favorites";
import type { KnownFolderId } from "../lib/types";
import { KNOWN_FOLDER_LABELS, usePlaces } from "../state/places";

/** Icono propio y color de cada ubicación de Acceso rápido. */
const PLACE_STYLE: Record<KnownFolderId, { icon: ReactElement; tone: string }> = {
  desktop: { icon: <Desktop24Filled />, tone: "#0078d4" },
  downloads: { icon: <ArrowDownload24Filled />, tone: "#107c10" },
  documents: { icon: <Document24Filled />, tone: "#4f6bed" },
  pictures: { icon: <Image24Filled />, tone: "#038387" },
  music: { icon: <MusicNote224Filled />, tone: "#ca5010" },
  videos: { icon: <Video24Filled />, tone: "#8764b8" },
  home: { icon: <Person24Filled />, tone: "#c239b3" },
};

interface HomeViewProps {
  onNavigate: (location: Location) => void;
  onOpenInNewTab: (location: Location) => void;
  /** Abre un favorito: carpeta o comprimido en la pestaña, archivo con su aplicación. */
  onOpenFavorite: (favorite: Favorite) => void;
  /** Va a la carpeta del favorito y lo deja seleccionado. */
  onRevealFavorite: (favorite: Favorite) => void;
}

/** Inicio: de momento solo Acceso rápido. Los recientes dependen del sistema (fase 4). */
export function HomeView({ onNavigate, onOpenInNewTab, onOpenFavorite, onRevealFavorite }: HomeViewProps) {
  const { knownFolders, error } = usePlaces();
  const { favorites, remove } = useFavorites();
  const menu = useMenu();

  return (
    <div className="page">
      <section className="page-section" aria-labelledby="quick-access">
        <h2 id="quick-access" className="page-heading">
          Acceso rápido
        </h2>
        {knownFolders.length === 0 && error ? (
          <p className="page-message">{error}</p>
        ) : (
          <div className="place-grid">
            {knownFolders.map((folder) => {
              const style = PLACE_STYLE[folder.id];
              return (
                <button
                  key={folder.path}
                  type="button"
                  className="place-tile"
                  title={folder.path}
                  onDoubleClick={() => onNavigate(folder.path)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      onNavigate(folder.path);
                    }
                  }}
                  onMouseDown={(e) => {
                    if (e.button === 1) {
                      e.preventDefault();
                      onOpenInNewTab(folder.path);
                    }
                  }}
                >
                  <span className="place-badge" style={{ "--tone": style.tone } as CSSProperties} aria-hidden>
                    {style.icon}
                  </span>
                  <span className="place-text">
                    <span className="place-name">
                      {folder.id === "home" ? folder.folderName : KNOWN_FOLDER_LABELS[folder.id]}
                    </span>
                    <span className="place-sub">{folder.id === "home" ? "Carpeta personal" : "Este equipo"}</span>
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </section>

      {favorites.length > 0 && (
        <section className="page-section" aria-labelledby="favorites">
          <h2 id="favorites" className="page-heading">
            Favoritos
          </h2>
          <div className="favorite-list">
            {favorites.map((favorite) => (
              <button
                key={favorite.path}
                type="button"
                className="favorite-row"
                title={displayPath(favorite.path)}
                onDoubleClick={() => onOpenFavorite(favorite)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    e.preventDefault();
                    onOpenFavorite(favorite);
                  }
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  menu.open({
                    label: `Opciones de ${favorite.name}`,
                    anchor: { type: "point", x: e.clientX, y: e.clientY },
                    entries: [
                      { kind: "item", label: "Abrir", onSelect: () => onOpenFavorite(favorite) },
                      { kind: "item", label: "Abrir la ubicación", onSelect: () => onRevealFavorite(favorite) },
                      { kind: "separator" },
                      { kind: "item", label: "Quitar de favoritos", onSelect: () => remove([favorite.path]) },
                    ],
                  });
                }}
              >
                <FileIcon isDir={favorite.isDir} extension={favorite.extension} size={20} />
                <span className="favorite-name">{favorite.name}</span>
                <span className="favorite-location">{displayPath(parentLocation(favorite.path) ?? "")}</span>
              </button>
            ))}
          </div>
        </section>
      )}
    </div>
  );
}
