import { getCurrentWindow } from "@tauri-apps/api/window";
import { useEffect, useState } from "react";
import { runtimeAvailable } from "../lib/api";

const appWindow = runtimeAvailable ? getCurrentWindow() : null;

/** Minimizar, maximizar/restaurar y cerrar, dibujados como en Windows 11. */
export function WindowControls() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!appWindow) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;
    const sync = () =>
      appWindow.isMaximized().then((value) => {
        if (disposed) return;
        setMaximized(value);
        document.documentElement.dataset.maximized = String(value);
      });
    sync();
    appWindow.onResized(sync).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  return (
    <div className="window-controls">
      <button type="button" className="window-control" aria-label="Minimizar" title="Minimizar" onClick={() => appWindow?.minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
          <path d="M0 5h10" stroke="currentColor" />
        </svg>
      </button>
      <button
        type="button"
        className="window-control"
        aria-label={maximized ? "Restaurar" : "Maximizar"}
        title={maximized ? "Restaurar" : "Maximizar"}
        onClick={() => appWindow?.toggleMaximize()}
      >
        {maximized ? (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <path d="M2.5 2.5V1.5a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" fill="none" stroke="currentColor" />
            <rect x="0.5" y="2.5" width="7" height="7" rx="1" fill="none" stroke="currentColor" />
          </svg>
        ) : (
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
            <rect x="0.5" y="0.5" width="9" height="9" rx="1" fill="none" stroke="currentColor" />
          </svg>
        )}
      </button>
      <button type="button" className="window-control window-control--close" aria-label="Cerrar" title="Cerrar" onClick={() => appWindow?.close()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden>
          <path d="M0.5 0.5l9 9M9.5 0.5l-9 9" stroke="currentColor" />
        </svg>
      </button>
    </div>
  );
}

export function closeWindow() {
  appWindow?.close();
}

export function setWindowTitle(title: string) {
  document.title = title;
  appWindow?.setTitle(title).catch(() => {
    // El título de la barra de tareas es cosmético; si falla no hay que avisar.
  });
}
