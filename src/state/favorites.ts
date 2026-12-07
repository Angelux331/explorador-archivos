import { useCallback, useEffect, useState } from "react";

/** Archivo o carpeta marcado con «Añadir a favoritos». */
export interface Favorite {
  path: string;
  name: string;
  isDir: boolean;
  extension: string | null;
}

const KEY = "explorador.favoritos";
const EVENT = "explorador:favoritos";

function read(): Favorite[] {
  try {
    const raw = localStorage.getItem(KEY);
    const list = raw ? (JSON.parse(raw) as Favorite[]) : [];
    return Array.isArray(list) ? list.filter((f) => typeof f?.path === "string") : [];
  } catch {
    return [];
  }
}

function write(list: Favorite[]) {
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
  } catch {
    // Sin almacenamiento, los favoritos duran lo que la sesión.
  }
  window.dispatchEvent(new Event(EVENT));
}

/** Favoritos guardados en este equipo, compartidos entre pestañas de la ventana. */
export function useFavorites() {
  const [favorites, setFavorites] = useState<Favorite[]>(read);

  useEffect(() => {
    const sync = () => setFavorites(read());
    window.addEventListener(EVENT, sync);
    window.addEventListener("storage", sync);
    return () => {
      window.removeEventListener(EVENT, sync);
      window.removeEventListener("storage", sync);
    };
  }, []);

  const isFavorite = useCallback((path: string) => favorites.some((f) => f.path === path), [favorites]);

  const add = useCallback((items: Favorite[]) => {
    const current = read();
    write([...current, ...items.filter((item) => !current.some((f) => f.path === item.path))]);
  }, []);

  const remove = useCallback((paths: string[]) => {
    write(read().filter((f) => !paths.includes(f.path)));
  }, []);

  return { favorites, isFavorite, add, remove };
}
