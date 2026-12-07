import { Apps20Regular, FolderOpen20Regular, Search16Regular } from "@fluentui/react-icons";
import { open as pickPath } from "@tauri-apps/plugin-dialog";
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { api, assetUrl, errorMessage } from "../lib/api";
import type { AppInfo, Entry } from "../lib/types";

interface OpenWithDialogProps {
  items: Entry[];
  onClose: () => void;
  onError: (message: string) => void;
  onDone: (message: string) => void;
}

/**
 * «Elegir otra aplicación…»: todas las aplicaciones instaladas, no solo las que
 * declaran el tipo del archivo, con búsqueda y la opción de usarla siempre.
 */
export function OpenWithDialog({ items, onClose, onError, onDone }: OpenWithDialogProps) {
  const ref = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const [apps, setApps] = useState<AppInfo[] | null>(null);
  const [query, setQuery] = useState("");
  const [chosen, setChosen] = useState<string | null>(null);
  const [always, setAlways] = useState(false);
  const [busy, setBusy] = useState(false);

  // «Usar siempre» solo tiene sentido si todo lo elegido es del mismo tipo.
  const extensions = new Set(items.map((e) => e.extension ?? ""));
  const extension = extensions.size === 1 ? [...extensions][0] : null;

  // Solo al abrir: la lista se pide una vez aunque la ventana principal se redibuje.
  const onErrorRef = useRef(onError);
  onErrorRef.current = onError;
  useEffect(() => {
    api.allApps().then(setApps, (e) => onErrorRef.current(errorMessage(e)));
    const previous = document.activeElement as HTMLElement | null;
    searchRef.current?.focus();
    return () => previous?.focus?.();
  }, []);

  const visible = useMemo(() => {
    const needle = query.trim().toLocaleLowerCase("es");
    return (apps ?? []).filter((app) => !needle || app.name.toLocaleLowerCase("es").includes(needle));
  }, [apps, query]);

  const open = async (appId: string | null = chosen) => {
    if (!appId || busy) return;
    setBusy(true);
    const paths = items.map((e) => e.path);
    try {
      if (always && extension) await api.setDefaultApp(appId, paths[0]);
      await api.openWith(appId, paths);
      const name = apps?.find((a) => a.id === appId)?.name ?? "la aplicación";
      if (always && extension) onDone(`${name} abrirá siempre los archivos .${extension}.`);
      onClose();
    } catch (e) {
      onError(errorMessage(e));
      setBusy(false);
    }
  };

  /** Elegir a mano un programa del disco (ejecutable, AppImage o archivo .desktop). */
  const browse = async () => {
    try {
      const windows = navigator.userAgent.includes("Windows");
      const program = await pickPath({
        title: "Elige el programa con el que abrir",
        multiple: false,
        directory: false,
        defaultPath: windows ? "C:\\Program Files" : "/usr/share/applications",
      });
      if (typeof program !== "string") return;
      setBusy(true);
      await api.openWithProgram(program, items.map((e) => e.path));
      onClose();
    } catch (e) {
      onError(errorMessage(e));
      setBusy(false);
    }
  };

  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const index = visible.findIndex((a) => a.id === chosen);
      const next = e.key === "ArrowDown" ? Math.min(index + 1, visible.length - 1) : Math.max(index - 1, 0);
      const app = visible[next];
      if (app) {
        setChosen(app.id);
        ref.current?.querySelector(`[data-app="${CSS.escape(app.id)}"]`)?.scrollIntoView({ block: "nearest" });
      }
    } else if (e.key === "Enter" && chosen) {
      e.preventDefault();
      void open();
    }
  };

  const subject = items.length === 1 ? `«${items[0].name}»` : `${items.length} archivos`;

  return (
    <div className="dialog-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={ref} className="dialog open-with" role="dialog" aria-modal="true" aria-labelledby="open-with-title" onKeyDown={onKeyDown}>
        <div className="open-with-head">
          <h2 id="open-with-title" className="dialog-title">
            ¿Con qué quieres abrir {subject}?
          </h2>
          <label className="searchbox open-with-search">
            <input
              ref={searchRef}
              type="search"
              value={query}
              placeholder="Buscar aplicaciones"
              aria-label="Buscar aplicaciones"
              spellCheck={false}
              onChange={(e) => setQuery(e.target.value)}
            />
            <Search16Regular className="searchbox-icon" aria-hidden />
          </label>
        </div>
        <div className="open-with-list" role="listbox" aria-label="Aplicaciones instaladas">
          {apps === null && <p className="open-with-empty">Buscando aplicaciones…</p>}
          {apps !== null && visible.length === 0 && <p className="open-with-empty">Ninguna aplicación coincide con la búsqueda.</p>}
          {visible.map((app) => (
            <div
              key={app.id}
              role="option"
              aria-selected={chosen === app.id}
              data-app={app.id}
              className={`open-with-app${chosen === app.id ? " is-selected" : ""}`}
              title={app.id}
              onClick={() => setChosen(app.id)}
              onDoubleClick={() => void open(app.id)}
            >
              {app.icon ? <img className="open-with-icon" src={assetUrl(app.icon)} alt="" draggable={false} /> : <Apps20Regular className="open-with-icon" />}
              <span>{app.name}</span>
            </div>
          ))}
        </div>
        {extension !== null && (
          <label className="open-with-always">
            <input type="checkbox" checked={always} onChange={(e) => setAlways(e.target.checked)} />
            Usar siempre esta aplicación para abrir los archivos {extension ? `.${extension}` : "de este tipo"}
          </label>
        )}
        <div className="dialog-actions">
          <button type="button" className="button open-with-browse" disabled={busy} onClick={() => void browse()}>
            <FolderOpen20Regular aria-hidden />
            Buscar otra aplicación en el equipo…
          </button>
          <button type="button" className="button button--primary" disabled={!chosen || busy} onClick={() => void open()}>
            Abrir
          </button>
          <button type="button" className="button" onClick={onClose}>
            Cancelar
          </button>
        </div>
      </div>
    </div>
  );
}
