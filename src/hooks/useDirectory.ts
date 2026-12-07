import { useEffect, useState } from "react";
import { api, errorMessage } from "../lib/api";
import { isArchiveLocation } from "../lib/locations";
import type { DirListing } from "../lib/types";

export interface DirectoryState {
  /** La ruta pedida; puede no coincidir con `listing.path` mientras carga. */
  path: string | null;
  loading: boolean;
  listing: DirListing | null;
  error: string | null;
}

/**
 * Lee una carpeta del disco. Al recargar (`reloadKey`) conserva el listado
 * anterior mientras llega el nuevo para que la vista no parpadee.
 */
export function useDirectory(path: string | null, reloadKey: number): DirectoryState {
  const [state, setState] = useState<DirectoryState>({
    path,
    loading: path !== null,
    listing: null,
    error: null,
  });

  useEffect(() => {
    if (path === null) {
      setState({ path, loading: false, listing: null, error: null });
      return;
    }
    let cancelled = false;
    setState((prev) => ({
      path,
      loading: true,
      listing: prev.listing?.path === path ? prev.listing : null,
      error: null,
    }));
    (isArchiveLocation(path) ? api.listArchive(path) : api.listDir(path)).then(
      (listing) => {
        if (!cancelled) setState({ path, loading: false, listing, error: null });
      },
      (e) => {
        if (!cancelled) setState({ path, loading: false, listing: null, error: errorMessage(e) });
      },
    );
    return () => {
      cancelled = true;
    };
  }, [path, reloadKey]);

  return state;
}
