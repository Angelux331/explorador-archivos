import {
  Apps20Regular,
  ArrowClockwise20Regular,
  ArrowRotateClockwise20Regular,
  ArrowRotateCounterclockwise20Regular,
  Bluetooth20Regular,
  ClipboardPaste20Regular,
  Copy20Regular,
  Cut20Regular,
  Delete20Regular,
  DeleteDismiss20Regular,
  DocumentAdd20Regular,
  ErrorCircle20Regular,
  FolderAdd20Regular,
  FolderZip20Regular,
  Info20Regular,
  Mail20Regular,
  MoreHorizontal20Regular,
  Open20Regular,
  Rename20Regular,
  Share20Regular,
  Star20Regular,
  StarOff20Regular,
  TabDesktopNewPage20Regular,
  Wallpaper20Regular,
  WindowConsole20Regular,
} from "@fluentui/react-icons";
import { open as pickPath } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useEffectEvent, useMemo, useReducer, useRef, useState } from "react";
import { AddToArchiveDialog } from "./components/AddToArchiveDialog";
import {
  CommandBar,
  READ_ONLY_ARCHIVE,
  sortMenuEntries,
  viewMenuEntries,
  type FileActions,
} from "./components/CommandBar";
import { DialogProvider, useDialog } from "./components/Dialog";
import { OptionsDialog } from "./components/OptionsDialog";
import { MenuProvider, useMenu, type MenuEntry } from "./components/Menu";
import { NavBar } from "./components/NavBar";
import { OpenWithDialog } from "./components/OpenWithDialog";
import { PropertiesDialog } from "./components/PropertiesDialog";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { TitleBar } from "./components/TitleBar";
import { ToastProvider, useNotify } from "./components/Toasts";
import { Transfers } from "./components/Transfers";
import { closeWindow, setWindowTitle } from "./components/WindowControls";
import { useDirectory } from "./hooks/useDirectory";
import { api, assetUrl, errorMessage, onFolderChanged, onFolderGone, runtimeAvailable } from "./lib/api";
import { getCurrentWebview, type DragDropEvent as DragDropPayload } from "@tauri-apps/api/webview";
import { pluralize } from "./lib/format";
import {
  archiveRoot,
  displayPath,
  HOME,
  isArchiveFile,
  isArchiveLocation,
  isVirtual,
  parentLocation,
  parentPath,
  parseArchiveLocation,
  splitArchivePath,
  THIS_PC,
  virtualFromInput,
  type Location,
} from "./lib/locations";
import { loadPrefs, savePrefs, stepView, viewFromMenu, type Preferences, type ViewMode } from "./lib/prefs";
import { EMPTY_SELECTION, invertSelection, pruneSelection, selectAll, type Selection } from "./lib/selection";
import { sortEntries, type SortOrder } from "./lib/sorting";
import type { Capabilities, DirListing, Entry, TransferOutcome } from "./lib/types";
import { useFavorites } from "./state/favorites";
import { FileOpsProvider, useFileOps } from "./state/fileOps";
import { PlacesProvider, usePlaces } from "./state/places";
import { activeTab, currentLocation, initialTabs, tabsReducer } from "./state/tabs";
import { FolderView, type Point } from "./views/FolderView";
import { HomeView } from "./views/HomeView";
import { ThisPcView } from "./views/ThisPcView";

const MAX_FILES_TO_OPEN = 15;

/** Formatos que el backend sabe girar sin cambiar de formato. */
const ROTATABLE = new Set(["jpg", "jpeg", "png", "webp", "bmp"]);
/** Formatos que los escritorios aceptan como fondo. */
const WALLPAPER = new Set(["jpg", "jpeg", "png", "webp", "bmp"]);

/** Ctrl+Mayús+número cambia de vista, como en el Explorador. */
const VIEW_BY_DIGIT: Record<string, ViewMode> = {
  Digit1: "xlarge",
  Digit2: "large",
  Digit3: "medium",
  Digit6: "details",
};

/** La carpeta abierta como elemento, para enseñar sus propiedades sin selección. */
function folderEntry(listing: DirListing, name: string): Entry {
  return {
    name,
    path: listing.path,
    isDir: true,
    isSymlink: false,
    size: null,
    modified: null,
    created: null,
    accessed: null,
    extension: null,
    hidden: false,
    readonly: false,
  };
}

export default function App() {
  return (
    <PlacesProvider>
      <MenuProvider>
        <ToastProvider>
          <DialogProvider>
            <FileOpsProvider>
              <Explorer />
              <Transfers />
            </FileOpsProvider>
          </DialogProvider>
        </ToastProvider>
      </MenuProvider>
    </PlacesProvider>
  );
}

function extensionOf(name: string): string {
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

function Explorer() {
  const places = usePlaces();
  const { labelFor } = places;
  const menu = useMenu();
  const notify = useNotify();
  const ask = useDialog();
  const fileOps = useFileOps();

  // La app siempre arranca en Inicio, con una sola pestaña.
  const [tabs, dispatch] = useReducer(tabsReducer, undefined, () => initialTabs([HOME]));
  const tab = activeTab(tabs);
  const location = currentLocation(tab);
  const folderPath = isVirtual(location) ? null : location;
  /** Dentro de un ZIP o RAR: se navega y se copia, pero no se modifica. */
  const readOnly = isArchiveLocation(location);
  const currentArchive = parseArchiveLocation(location)?.archive ?? null;

  const [reloadKey, setReloadKey] = useState(0);
  const directory = useDirectory(folderPath, reloadKey);
  const listing = directory.listing && directory.listing.path === folderPath ? directory.listing : null;

  const [prefs, setPrefs] = useState<Preferences>(loadPrefs);
  const [query, setQuery] = useState("");
  const [selection, setSelection] = useState<Selection>(EMPTY_SELECTION);
  const [editingAddress, setEditingAddress] = useState(false);
  const [renaming, setRenaming] = useState<string | null>(null);
  const [propertiesFor, setPropertiesFor] = useState<Entry[] | null>(null);
  const [optionsOpen, setOptionsOpen] = useState(false);
  const [openWithFor, setOpenWithFor] = useState<Entry[] | null>(null);
  const [addToArchive, setAddToArchive] = useState<Entry[] | null>(null);
  // Qué permite este equipo (abrir con, compartir, fondo, compresores).
  const [caps, setCaps] = useState<Capabilities | null>(null);
  const favorites = useFavorites();
  // Lo recién creado, pegado o renombrado se selecciona en cuanto aparece en el listado.
  const [pendingSelect, setPendingSelect] = useState<string[] | null>(null);
  const [pendingRename, setPendingRename] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);

  useEffect(() => savePrefs(prefs), [prefs]);

  const refreshCapabilities = useCallback(() => {
    api.capabilities().then(setCaps, () => {});
  }, []);
  useEffect(refreshCapabilities, [refreshCapabilities]);

  useEffect(() => setWindowTitle(labelFor(location)), [location, labelFor]);

  // Cada carpeta empieza sin búsqueda, selección ni edición.
  useEffect(() => {
    setQuery("");
    setSelection(EMPTY_SELECTION);
    setEditingAddress(false);
    setRenaming(null);
    setPendingSelect(null);
    setPendingRename(null);
  }, [location, tab.id]);

  const visible = useMemo(() => {
    if (!listing) return [];
    const needle = query.trim().toLocaleLowerCase("es");
    const filtered = listing.entries.filter(
      (e) => (prefs.showHidden || !e.hidden) && (!needle || e.name.toLocaleLowerCase("es").includes(needle)),
    );
    return sortEntries(filtered, prefs.sort);
  }, [listing, query, prefs.showHidden, prefs.sort]);

  const visiblePaths = useMemo(() => visible.map((e) => e.path), [visible]);

  // Al actualizar se mantiene la selección de lo que sigue existiendo.
  useEffect(() => setSelection((sel) => pruneSelection(sel, visiblePaths)), [visiblePaths]);

  useEffect(() => {
    if (pendingSelect) {
      const present = pendingSelect.filter((p) => visiblePaths.includes(p));
      if (present.length > 0) {
        setSelection({ selected: new Set(present), anchor: present[0], focus: present[0] });
        setPendingSelect(null);
      }
    }
    if (pendingRename && visiblePaths.includes(pendingRename)) {
      setRenaming(pendingRename);
      setPendingRename(null);
    }
  }, [visiblePaths, pendingSelect, pendingRename]);

  const selectedEntries = (sel: Selection) => visible.filter((e) => sel.selected.has(e.path));
  const reloadListing = () => setReloadKey((k) => k + 1);

  // --- navegación -----------------------------------------------------------

  const navigate = useCallback((target: Location) => dispatch({ type: "navigate", location: target }), []);
  const openInNewTab = useCallback(
    (target: Location) => dispatch({ type: "newTab", location: target, activate: false }),
    [],
  );

  const goUp = () => {
    if (isVirtual(location)) return;
    const parent = listing ? listing.parent : parentLocation(location);
    navigate(parent ?? THIS_PC);
  };

  const refresh = () => {
    reloadListing();
    places.refreshDrives();
  };

  const closeTab = (id: string) => {
    if (tabs.tabs.length <= 1) closeWindow();
    else dispatch({ type: "closeTab", id });
  };

  const submitAddress = async (text: string) => {
    const special = virtualFromInput(text);
    if (special) return navigate(special);
    if (!text.trim()) return;
    // «…/fotos.zip/2024» abre esa carpeta dentro del comprimido.
    const inArchive = splitArchivePath(text);
    if (inArchive) {
      try {
        const resolved = await api.resolvePath(inArchive.archive);
        if (!resolved.isDir) return navigate(archiveRoot(resolved.path, inArchive.inner));
      } catch {
        // No es un comprimido existente: se trata como una ruta normal.
      }
    }
    try {
      const resolved = await api.resolvePath(text);
      if (resolved.isDir) navigate(resolved.path);
      else await api.openItem(resolved.path);
    } catch (e) {
      notify(errorMessage(e), "error");
    }
  };

  // --- abrir y copiar ruta --------------------------------------------------

  const openFile = async (entry: Entry) => {
    try {
      if (isArchiveLocation(entry.path)) await api.openArchiveItem(entry.path);
      else await api.openItem(entry.path, prefs.sort);
    } catch (e) {
      notify(errorMessage(e), "error");
    }
  };

  const openSelection = (sel: Selection = selection) => {
    const items = selectedEntries(sel);
    // Los comprimidos se abren como carpetas, igual que en Windows 11.
    const places = items.filter((e) => e.isDir || isArchiveFile(e)).map((e) => (e.isDir ? e.path : archiveRoot(e.path)));
    const files = items.filter((e) => !e.isDir && !isArchiveFile(e));
    if (files.length > MAX_FILES_TO_OPEN) {
      notify(`Selecciona como máximo ${MAX_FILES_TO_OPEN} archivos para abrirlos a la vez.`, "error");
      return;
    }
    files.forEach(openFile);
    if (places.length === 1 && files.length === 0) navigate(places[0]);
    else places.forEach((place) => openInNewTab(place));
  };

  const copyPaths = async (sel: Selection = selection) => {
    const chosen = selectedEntries(sel).map((e) => displayPath(e.path));
    const paths = chosen.length ? chosen : folderPath ? [displayPath(folderPath)] : [];
    if (paths.length === 0) return;
    try {
      await navigator.clipboard.writeText(paths.map((p) => `"${p}"`).join("\n"));
      notify(paths.length === 1 ? "Ruta copiada al portapapeles." : `${paths.length} rutas copiadas al portapapeles.`);
    } catch {
      notify("No se pudo acceder al portapapeles.", "error");
    }
  };

  // --- operaciones con archivos ---------------------------------------------

  const refuseReadOnly = () => {
    notify(READ_ONLY_ARCHIVE);
  };

  const createItem = async (kind: "folder" | "text") => {
    if (!folderPath) return;
    if (readOnly) return refuseReadOnly();
    try {
      const created = kind === "folder" ? await api.createFolder(folderPath) : await api.createTextFile(folderPath);
      setQuery("");
      setPendingSelect([created]);
      setPendingRename(created);
      reloadListing();
    } catch (e) {
      notify(errorMessage(e), "error");
    }
  };

  const toClipboard = (mode: "copy" | "cut", sel: Selection = selection) => {
    const paths = selectedEntries(sel).map((e) => e.path);
    if (paths.length > 0) fileOps.setClipboard({ mode, paths });
  };

  const pasteInto = (destination: string | null) => {
    // Sin mirar canPaste: al volver de otra aplicación puede no estar al día; paste() lee el sistema.
    if (destination) void fileOps.paste(destination);
  };

  const startRename = (sel: Selection = selection) => {
    if (readOnly) return refuseReadOnly();
    const items = selectedEntries(sel);
    if (items.length === 1) setRenaming(items[0].path);
  };

  const commitRename = async (entry: Entry, newName: string): Promise<boolean> => {
    if (!entry.isDir && extensionOf(entry.name) !== extensionOf(newName)) {
      const answer = await ask({
        title: "Cambiar nombre",
        warning: true,
        message: "Si cambias la extensión del nombre de archivo, puede que el archivo deje de funcionar. ¿Quieres cambiarla?",
        buttons: [
          { value: "yes", label: "Sí", primary: true },
          { value: "no", label: "No" },
        ],
      });
      if (answer !== "yes") return false;
    }
    try {
      const renamed = await api.renameItem(entry.path, newName);
      setRenaming(null);
      setPendingSelect([renamed]);
      reloadListing();
      return true;
    } catch (e) {
      notify(errorMessage(e), "error");
      return false;
    }
  };

  const trashSelection = async (sel: Selection = selection) => {
    const paths = selectedEntries(sel).map((e) => e.path);
    if (paths.length === 0) return;
    if (readOnly) return refuseReadOnly();
    try {
      await api.trashItems(paths);
      notify(
        paths.length === 1
          ? "Se ha enviado a la papelera."
          : `${pluralize(paths.length, "elemento enviado", "elementos enviados")} a la papelera.`,
      );
    } catch (e) {
      notify(errorMessage(e), "error");
    }
    reloadListing();
  };

  const deleteSelectionPermanently = async (sel: Selection = selection) => {
    const items = selectedEntries(sel);
    if (items.length === 0) return;
    if (readOnly) return refuseReadOnly();
    const answer = await ask({
      title: items.length === 1 ? (items[0].isDir ? "Eliminar carpeta" : "Eliminar archivo") : "Eliminar varios elementos",
      warning: true,
      message:
        items.length === 1
          ? `¿Seguro que quieres eliminar permanentemente «${items[0].name}»? No se podrá recuperar desde la papelera.`
          : `¿Seguro que quieres eliminar permanentemente estos ${items.length} elementos? No se podrán recuperar desde la papelera.`,
      buttons: [
        { value: "delete", label: "Eliminar", danger: true },
        { value: "cancel", label: "Cancelar", primary: true, focus: true },
      ],
    });
    if (answer !== "delete") return;
    try {
      await api.deleteItems(items.map((e) => e.path));
    } catch (e) {
      notify(errorMessage(e), "error");
    }
    reloadListing();
  };

  // El comprimido que «Extraer todo» extraería: en el que estamos o el único seleccionado.
  const archiveToExtract = (sel: Selection = selection): string | null => {
    if (currentArchive) return currentArchive;
    const items = selectedEntries(sel);
    return items.length === 1 && isArchiveFile(items[0]) ? items[0].path : null;
  };

  const actions: FileActions = {
    newFolder: () => void createItem("folder"),
    newTextFile: () => void createItem("text"),
    cut: () => (readOnly ? refuseReadOnly() : toClipboard("cut")),
    copy: () => toClipboard("copy"),
    paste: () => (readOnly ? refuseReadOnly() : pasteInto(folderPath)),
    rename: () => startRename(),
    trash: () => void trashSelection(),
    extractAll: () => {
      const archive = archiveToExtract();
      if (archive) void fileOps.extractAll(archive);
    },
  };

  // Al terminar una copia o un movimiento: recargar y, si fue aquí, seleccionar lo pegado.
  // El Gestor de archivadores (u otra app) terminó de escribir en una carpeta.
  const onExternalChange = useEffectEvent((path: string) => {
    if (path === folderPath) reloadListing();
  });
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    onFolderChanged((path) => onExternalChange(path)).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // Vigilar la carpeta abierta: si otra app la cambia (borrar una foto en el
  // visor, una descarga que termina…), llega «folder-changed» y se relee.
  // Dentro de un comprimido no hay nada que vigilar.
  useEffect(() => {
    if (!runtimeAvailable) return;
    void api.watchFolder(folderPath && !isArchiveLocation(folderPath) ? folderPath : null).catch(() => {});
  }, [folderPath]);

  // Al volver a la ventana se relee también: red de seguridad para las unidades
  // de red o USB, donde el sistema no siempre avisa de los cambios.
  const onWindowFocus = useEffectEvent(() => {
    if (folderPath && !isArchiveLocation(folderPath)) reloadListing();
  });
  useEffect(() => {
    const onFocus = () => onWindowFocus();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, []);

  // La carpeta abierta desapareció: en vez de una lista vacía, la de arriba.
  const onOpenFolderGone = useEffectEvent((path: string) => {
    if (path !== folderPath) return;
    notify(`«${labelFor(path)}» ya no existe. Se muestra la carpeta que la contenía.`);
    goUp();
  });
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;
    onFolderGone((path) => onOpenFolderGone(path)).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  // --- Arrastrar y soltar ---------------------------------------------------
  // Dentro de la ventana el arrastre es propio: una tarjeta con la miniatura
  // sigue al ratón, la carpeta de destino se ilumina y al soltar se mueve (Ctrl
  // copia, Esc cancela). Si el ratón sale de la ventana pasa al arrastre del
  // sistema, para soltar en otra aplicación. Lo que llega de otras aplicaciones
  // lo entrega Tauri (evento de arrastrar y soltar) con sus rutas.

  /** Carpeta en la que caería lo soltado en ese punto (píxeles CSS). */
  const dropTargetAt = (x: number, y: number): { path: string; element: HTMLElement | null } | null => {
    // Puede ser un trozo del icono (SVG), no solo HTML: vale toda la carpeta.
    const hit = document.elementFromPoint(x, y);
    if (!hit) return null;
    const place = hit.closest<HTMLElement>("[data-drop-path]");
    if (place?.dataset.dropPath) return { path: place.dataset.dropPath, element: place };
    if (readOnly || !folderPath) return null;
    const folder = hit.closest<HTMLElement>('[role="option"][data-dir]');
    if (folder?.dataset.path) return { path: folder.dataset.path, element: folder };
    if (hit.closest('[role="listbox"], .folder-empty')) return { path: folderPath, element: null };
    return null;
  };

  /** ¿Se puede soltar `sources` en `destination`? (null si sí; si no, el motivo). */
  const dropProblem = (sources: string[], destination: string): "self" | "same" | null => {
    // Rutas comparadas como el sistema: sin barra final y, en Windows, sin mayúsculas.
    const norm = (p: string) => (p.includes("\\") ? p.toLowerCase() : p).replace(/[\\/]+$/, "");
    const inside = (child: string, parent: string) => {
      const c = norm(child);
      const q = norm(parent);
      return c === q || c.startsWith(`${q}\\`) || c.startsWith(`${q}/`);
    };
    if (sources.some((source) => inside(destination, source))) return "self";
    // Soltar en la carpeta en la que ya están no hace nada (como en el Explorador).
    if (sources.every((source) => norm(parentPath(source) ?? "") === norm(destination))) return "same";
    return null;
  };

  const highlighted = useRef<HTMLElement | null>(null);
  const highlight = (element: HTMLElement | null) => {
    if (highlighted.current === element) return;
    highlighted.current?.classList.remove("is-drop-target");
    element?.classList.add("is-drop-target");
    highlighted.current = element;
  };

  const dragOut = (paths: string[], at: Point) => {
    if (readOnly) {
      notify("Para sacar elementos de un archivo comprimido, cópialos y pégalos donde quieras.");
      return;
    }
    dragInside(paths, at);
  };

  const dragInside = (paths: string[], at: Point) => {
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    const rowOf = (path: string) => document.querySelector<HTMLElement>(`[role="option"][data-path="${CSS.escape(path)}"]`);
    const sources = paths.map(rowOf).filter((row): row is HTMLElement => row !== null);
    const origin = sources[0]?.getBoundingClientRect() ?? null;

    // Lo que se arrastra: la miniatura grande (o el icono) de los primeros,
    // en montón si son varios, con el número de elementos. Sin texto.
    const ghost = document.createElement("div");
    ghost.className = "drag-ghost";
    const pile = document.createElement("div");
    pile.className = "drag-ghost-pile";
    const visual = (row: HTMLElement): HTMLElement | null => {
      const thumb = row.querySelector<HTMLImageElement>("img.thumb.is-loaded:not(.thumb--icon)");
      if (thumb) {
        const img = document.createElement("img");
        img.className = "drag-ghost-thumb";
        img.src = thumb.src;
        img.alt = "";
        img.draggable = false;
        return img;
      }
      const icon = row.querySelector("svg, img.thumb");
      if (!icon) return null;
      const box = document.createElement("span");
      box.className = "drag-ghost-icon";
      box.append(icon.cloneNode(true));
      return box;
    };
    sources
      .slice(0, 3)
      .reverse()
      .forEach((row, k, all) => {
        const layer = visual(row);
        if (!layer) return;
        const depth = String(all.length - 1 - k);
        layer.classList.add("drag-ghost-layer");
        layer.style.setProperty("--depth", depth);
        pile.append(layer);
        // Sin miniatura cargada en la vista (Detalles, o aún no visible): se pide y
        // sustituye al icono en cuanto llega.
        if (layer.tagName !== "IMG" && row.dataset.dir === undefined && row.dataset.path) {
          void api
            .thumbnail(row.dataset.path)
            .then((file) => {
              if (!file || !layer.isConnected) return;
              const img = document.createElement("img");
              img.className = "drag-ghost-thumb drag-ghost-layer";
              img.style.setProperty("--depth", depth);
              img.alt = "";
              img.draggable = false;
              img.onload = () => layer.replaceWith(img);
              img.src = assetUrl(file);
            })
            .catch(() => {});
        }
      });
    if (paths.length > 1) {
      const badge = document.createElement("span");
      badge.className = "drag-ghost-badge num";
      badge.textContent = String(paths.length);
      pile.append(badge);
    }
    const plus = document.createElement("span");
    plus.className = "drag-ghost-copy";
    plus.textContent = "+";
    pile.append(plus);
    ghost.append(pile);
    document.body.append(ghost);
    document.documentElement.classList.add("is-dragging-items");
    sources.forEach((row) => row.classList.add("is-drag-source"));

    let x = at.x;
    let y = at.y;
    let copy = false;
    let target: { path: string; element: HTMLElement | null } | null = null;
    const place = () => {
      ghost.style.transform = `translate3d(${x + 8}px, ${y + 8}px, 0)`;
    };
    const update = () => {
      const hit = dropTargetAt(x, y);
      // El fondo de la carpeta en la que ya están, o una carpeta que se arrastra, no son destino.
      target = hit && dropProblem(paths, hit.path) === null ? hit : null;
      highlight(target?.element ?? null);
      ghost.classList.toggle("has-target", target !== null);
      ghost.classList.toggle("is-copy", copy);
    };
    // Un solo repintado por fotograma, por muy rápido que se mueva el ratón.
    let frame = 0;
    const schedule = () => {
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        place();
        update();
      });
    };

    const stop = () => {
      cancelAnimationFrame(frame);
      frame = 0;
      window.removeEventListener("mousemove", onMove, true);
      window.removeEventListener("mouseup", onUp, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("keyup", onKey, true);
      window.removeEventListener("blur", cancel);
      highlight(null);
      sources.forEach((row) => row.classList.remove("is-drag-source"));
      document.documentElement.classList.remove("is-dragging-items");
    };
    /** La tarjeta se va hacia `rect` (la carpeta, o de vuelta a su sitio) y desaparece. */
    const flyTo = (rect: DOMRect | null, shrink: number) => {
      if (reduce || !rect) return ghost.remove();
      const half = pile.offsetWidth / 2;
      const to = `translate3d(${rect.left + rect.width / 2 - half}px, ${rect.top + rect.height / 2 - half}px, 0) scale(${shrink})`;
      ghost.animate([{ transform: ghost.style.transform, opacity: 1 }, { transform: to, opacity: 0 }], {
        duration: shrink < 1 ? 200 : 240,
        easing: "cubic-bezier(0.16, 1, 0.3, 1)",
        fill: "forwards",
      }).onfinish = () => ghost.remove();
    };
    const cancel = () => {
      stop();
      flyTo(origin, 1);
    };

    const onMove = (e: globalThis.MouseEvent) => {
      if ((e.buttons & 1) === 0) return cancel();
      x = e.clientX;
      y = e.clientY;
      copy = e.ctrlKey;
      if (x < 0 || y < 0 || x >= window.innerWidth || y >= window.innerHeight) {
        // Fuera de la ventana: sigue el arrastre del sistema (otra aplicación).
        stop();
        ghost.remove();
        void api.startDrag(paths).catch((err) => notify(errorMessage(err), "error"));
        return;
      }
      schedule();
    };
    const onUp = (e: globalThis.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      x = e.clientX;
      y = e.clientY;
      copy = e.ctrlKey;
      update();
      const done = target;
      stop();
      if (!done) return flyTo(origin, 1);
      flyTo(done.element?.getBoundingClientRect() ?? null, 0.25);
      void fileOps.transfer(paths, done.path, copy ? "copy" : "move");
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && e.type === "keydown") {
        e.preventDefault();
        e.stopPropagation();
        return cancel();
      }
      if (e.key === "Control") {
        copy = e.type === "keydown";
        schedule();
      }
    };
    window.addEventListener("mousemove", onMove, true);
    window.addEventListener("mouseup", onUp, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("keyup", onKey, true);
    window.addEventListener("blur", cancel);
    place();
    update();
  };

  const onDragDrop = useEffectEvent(async (event: DragDropPayload) => {
    if (event.type === "leave") return highlight(null);
    const ratio = window.devicePixelRatio || 1;
    const target = dropTargetAt(event.position.x / ratio, event.position.y / ratio);
    if (event.type !== "drop") return highlight(target?.element ?? null);
    highlight(null);
    if (!target || event.paths.length === 0) return;
    const sources = event.paths;
    const problem = dropProblem(sources, target.path);
    if (problem === "self") notify("No se puede soltar una carpeta dentro de sí misma.", "error");
    if (problem) return;
    const mode = await api.dropMode(sources, target.path).catch(() => "copy" as const);
    await fileOps.transfer(sources, target.path, mode);
  });
  useEffect(() => {
    if (!runtimeAvailable) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((e) => void onDragDrop(e.payload))
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const onTransferFinished = useEffectEvent((outcome: TransferOutcome) => {
    reloadListing();
    if (outcome.destination === folderPath && outcome.created.length > 0) setPendingSelect(outcome.created);
    if (outcome.mode === "extract" && !outcome.error && !outcome.cancelled && outcome.destination !== folderPath) {
      notify(`Extracción completada en «${labelFor(outcome.destination)}».`);
    }
  });
  useEffect(() => fileOps.onTransferFinished((outcome) => onTransferFinished(outcome)), [fileOps.onTransferFinished]);

  // --- preferencias ---------------------------------------------------------

  /** Desde el menú Ver, la barra de estado o Ctrl+Mayús+número: los tamaños de siempre. */
  const setViewMode = (viewMode: ViewMode) => setPrefs((p) => ({ ...p, ...viewFromMenu(p, viewMode) }));
  const setSort = (sort: SortOrder) => setPrefs((p) => ({ ...p, sort }));
  const toggleHidden = () => setPrefs((p) => ({ ...p, showHidden: !p.showHidden }));

  // --- acciones del menú contextual de archivos ------------------------------

  const pathsOf = (sel: Selection) => selectedEntries(sel).map((e) => e.path);

  const fail = (e: unknown) => notify(errorMessage(e), "error");

  const openWithApp = (appId: string, paths: string[]) => {
    api.openWith(appId, paths).catch(fail);
  };

  const shareTo = (target: string, paths: string[]) => {
    api.shareItems(target, paths).catch(fail);
  };

  /** Botón Compartir de la barra: las mismas formas que el menú contextual. */
  const toolbarShare = (): { entries?: () => MenuEntry[]; reason?: string } => {
    const items = selectedEntries(selection);
    if (items.length === 0) return { reason: "Selecciona los archivos que quieres compartir." };
    if (readOnly) return { reason: READ_ONLY_ARCHIVE };
    if (items.some((e) => e.isDir)) return { reason: "Las carpetas no se pueden compartir; comprímelas primero." };
    if ((caps?.shareTargets.length ?? 0) === 0) return { reason: "No hay formas de compartir instaladas (correo o Bluetooth)." };
    return { entries: () => shareSubmenu(items.map((e) => e.path)) };
  };

  const setAsWallpaper = (entry: Entry) => {
    api.setWallpaper(entry.path).then(() => notify("Fondo de escritorio cambiado."), fail);
  };

  const openTerminal = (path: string) => {
    api.openTerminal(path).catch(fail);
  };

  /** «Abrir en Terminal» para una carpeta real (no dentro de un comprimido). */
  const terminalEntry = (path: string): MenuEntry => ({
    kind: "item",
    label: "Abrir en Terminal",
    icon: <WindowConsole20Regular />,
    onSelect: () => openTerminal(path),
  });

  const rotate = (paths: string[], clockwise: boolean) => {
    api.rotateImages(paths, clockwise).then(() => {
      setPendingSelect(paths);
      reloadListing();
      const side = clockwise ? "a la derecha" : "a la izquierda";
      notify(paths.length === 1 ? `Imagen girada ${side}.` : `${paths.length} imágenes giradas ${side}.`);
    }, (e) => {
      // Si una falla a mitad, las anteriores ya están giradas: se refresca igualmente.
      reloadListing();
      fail(e);
    });
  };

  const toggleFavorites = (items: Entry[], remove: boolean) => {
    if (remove) favorites.remove(items.map((e) => e.path));
    else
      favorites.add(
        items.map((e) => ({ path: e.path, name: e.name, isDir: e.isDir, extension: e.extension })),
      );
    notify(remove ? "Quitado de favoritos." : "Añadido a favoritos. Lo encontrarás en Inicio.");
  };

  /** Nombre propuesto para un comprimido: el del elemento, o el de la carpeta si son varios. */
  const archiveBaseName = (items: Entry[]) => {
    const first = items[0];
    if (!first) return "Archivo comprimido";
    if (items.length > 1) return (folderPath && labelFor(folderPath)) || "Archivo comprimido";
    return first.isDir || !first.name.includes(".") ? first.name : first.name.slice(0, first.name.lastIndexOf(".")) || first.name;
  };

  /** «Extraer ficheros…»: elegir la carpeta con el selector del sistema. */
  const extractToChosenFolder = async (archive: string) => {
    try {
      const folder = await pickPath({ directory: true, multiple: false, title: "Extraer en…", defaultPath: folderPath ?? undefined });
      if (typeof folder === "string") void fileOps.extractInto(archive, folder);
    } catch (e) {
      fail(e);
    }
  };

  const compressTo = (format: "zip" | "rar" | "7z" | "file-roller", items: Entry[], chosenName?: string) => {
    if (!folderPath || readOnly || items.length === 0) return;
    if (format === "file-roller") {
      api.compressWithApp(items.map((e) => e.path), folderPath).then(
        () => notify("Elige el nombre y el formato en el Gestor de archivadores."),
        fail,
      );
      return;
    }
    const name = chosenName ?? archiveBaseName(items);
    void fileOps.compress({ sources: items.map((e) => e.path), destination: folderPath, name, format });
  };

  /** Propiedades de lo seleccionado o, sin selección, de la carpeta abierta (como el Explorador). */
  const showProperties = (sel: Selection = selection) => {
    const items = selectedEntries(sel);
    if (items.length > 0) setPropertiesFor(items);
    else if (listing) setPropertiesFor([folderEntry(listing, labelFor(listing.path))]); // «Descargas», no «Downloads»
  };

  /** Submenú «Abrir con»: las aplicaciones se piden al abrirlo. */
  const openWithSubmenu = (items: Entry[]) => async (): Promise<MenuEntry[]> => {
    const paths = items.map((e) => e.path);
    const apps = await api.openWithApps(paths);
    const compatible: MenuEntry[] =
      apps.length === 0
        ? [{ kind: "item", label: "No hay aplicaciones compatibles instaladas", disabled: true }]
        : apps.map(
            (app): MenuEntry => ({
              kind: "item",
              label: app.isDefault ? `${app.name} (predeterminada)` : app.name,
              icon: app.icon ? <img className="menu-app-icon" src={assetUrl(app.icon)} alt="" draggable={false} /> : <Apps20Regular />,
              onSelect: () => openWithApp(app.id, paths),
            }),
          );
    // En Windows, «Elegir otra aplicación…» es el diálogo del sistema (todas las
    // aplicaciones y «Usar siempre»), que trabaja con un archivo cada vez.
    const native = caps?.nativeOpenWith === true;
    const chooseOther: MenuEntry =
      native && items.length > 1
        ? {
            kind: "item",
            label: "Elegir otra aplicación…",
            icon: <MoreHorizontal20Regular />,
            disabled: true,
            title: "En Windows, elige otra aplicación con un solo archivo seleccionado.",
          }
        : {
            kind: "item",
            label: "Elegir otra aplicación…",
            icon: <MoreHorizontal20Regular />,
            onSelect: () => (native ? api.openWithDialog(items[0].path).catch(fail) : setOpenWithFor(items)),
          };
    return [...compatible, { kind: "separator" }, chooseOther];
  };

  const shareSubmenu = (paths: string[]): MenuEntry[] => {
    const targets = caps?.shareTargets ?? [];
    if (targets.length === 0) {
      return [
        {
          kind: "item",
          label: "No hay formas de compartir instaladas",
          disabled: true,
          title: "Instala un programa de correo (Thunderbird, Evolution…) o activa el Bluetooth.",
        },
      ];
    }
    return targets.map(
      (target): MenuEntry => ({
        kind: "item",
        label: target.label,
        icon: target.id === "bluetooth" ? <Bluetooth20Regular /> : <Mail20Regular />,
        onSelect: () => shareTo(target.id, paths),
      }),
    );
  };

  const compressSubmenu = (items: Entry[]): MenuEntry[] =>
    (caps?.compressors ?? [{ id: "zip" as const, label: "Archivo ZIP", available: true, hint: null }]).map(
      (c): MenuEntry => ({
        kind: "item",
        label: c.label,
        icon: <FolderZip20Regular />,
        disabled: !c.available,
        title: c.hint ?? undefined,
        onSelect: () => compressTo(c.id, items),
      }),
    );

  /** Submenú «WinRAR», como el que añade WinRAR al Explorador de Windows. */
  const winrarSubmenu = (entry: Entry, items: Entry[]): MenuEntry[] => {
    const name = archiveBaseName(items);
    const canRar = caps?.winrar.compress === true;
    const separator = folderPath?.includes("\\") ? "\\" : "/";
    const extract: MenuEntry[] =
      items.length === 1 && isArchiveFile(entry) && folderPath
        ? [
            { kind: "item", label: "Extraer ficheros…", icon: <FolderZip20Regular />, onSelect: () => void extractToChosenFolder(entry.path) },
            { kind: "item", label: "Extraer aquí", onSelect: () => void fileOps.extractHere(entry.path, folderPath) },
            { kind: "item", label: `Extraer en «${archiveBaseName([entry])}${separator}»`, onSelect: () => void fileOps.extractAll(entry.path) },
            { kind: "separator" },
          ]
        : [];
    return [
      ...extract,
      { kind: "item", label: "Añadir al archivo…", icon: <FolderZip20Regular />, onSelect: () => setAddToArchive(items) },
      {
        kind: "item",
        label: `Añadir a «${name}.rar»`,
        disabled: !canRar,
        title: canRar ? undefined : "Instala el programa rar (RARLAB) para crear archivos RAR.",
        onSelect: () => compressTo("rar", items),
      },
      { kind: "item", label: `Añadir a «${name}.zip»`, onSelect: () => compressTo("zip", items) },
    ];
  };

  // --- menús contextuales ---------------------------------------------------

  /**
   * Menú de un archivo o carpeta. El compacto sigue el diseño de Windows 11
   * (acciones rápidas arriba y lista adaptada al tipo); «Mostrar más opciones»
   * o Mayús+clic derecho abre el menú completo.
   */
  const showItemMenu = (entry: Entry, point: Point, extended = false) => {
    let sel = selection;
    if (!sel.selected.has(entry.path)) {
      sel = { selected: new Set([entry.path]), anchor: entry.path, focus: entry.path };
      setSelection(sel);
    }
    refreshCapabilities();
    const items = selectedEntries(sel);
    const paths = pathsOf(sel);
    const many = items.length > 1;
    const archiveFile = !many && isArchiveFile(entry);
    const allFiles = items.every((e) => !e.isDir);
    const label = many ? `Opciones de ${pluralize(items.length, "elemento", "elementos")}` : `Opciones de ${entry.name}`;
    const anchor = { type: "point" as const, ...point };
    const locked = readOnly ? { disabled: true, title: READ_ONLY_ARCHIVE } : {};

    if (extended) {
      const entries: MenuEntry[] = [
        { kind: "item", label: "Abrir", icon: <Open20Regular />, shortcut: "Entrar", onSelect: () => openSelection(sel) },
        ...((entry.isDir || archiveFile) && !many
          ? [
              {
                kind: "item" as const,
                label: "Abrir en una nueva pestaña",
                icon: <TabDesktopNewPage20Regular />,
                onSelect: () => openInNewTab(entry.isDir ? entry.path : archiveRoot(entry.path)),
              },
            ]
          : []),
        ...(entry.isDir && !many && !readOnly ? [terminalEntry(entry.path)] : []),
        ...(archiveFile
          ? [
              { kind: "item" as const, label: "Extraer todo", icon: <FolderZip20Regular />, onSelect: () => void fileOps.extractAll(entry.path) },
              { kind: "item" as const, label: "Abrir con la aplicación del sistema", onSelect: () => void openFile(entry) },
            ]
          : []),
        { kind: "separator" },
        { kind: "item", label: "Cortar", icon: <Cut20Regular />, shortcut: "Ctrl+X", ...locked, onSelect: () => toClipboard("cut", sel) },
        { kind: "item", label: "Copiar", icon: <Copy20Regular />, shortcut: "Ctrl+C", onSelect: () => toClipboard("copy", sel) },
        ...(entry.isDir && !many && fileOps.canPaste && !readOnly
          ? [{ kind: "item" as const, label: "Pegar en esta carpeta", icon: <ClipboardPaste20Regular />, onSelect: () => pasteInto(entry.path) }]
          : []),
        {
          kind: "item",
          label: "Cambiar nombre",
          icon: <Rename20Regular />,
          shortcut: "F2",
          disabled: many || readOnly,
          title: readOnly ? READ_ONLY_ARCHIVE : undefined,
          onSelect: () => startRename(sel),
        },
        { kind: "item", label: "Eliminar", icon: <Delete20Regular />, shortcut: "Supr", ...locked, onSelect: () => void trashSelection(sel) },
        {
          kind: "item",
          label: "Eliminar permanentemente",
          icon: <DeleteDismiss20Regular />,
          shortcut: "Mayús+Supr",
          ...locked,
          onSelect: () => void deleteSelectionPermanently(sel),
        },
        { kind: "separator" },
        ...(currentArchive
          ? [{ kind: "item" as const, label: "Extraer todo", icon: <FolderZip20Regular />, onSelect: () => void fileOps.extractAll(currentArchive) }]
          : []),
        { kind: "item", label: "Copiar como ruta", shortcut: "Ctrl+Mayús+C", onSelect: () => copyPaths(sel) },
        { kind: "item", label: "Propiedades", icon: <Info20Regular />, shortcut: "Alt+Entrar", onSelect: () => showProperties(sel) },
      ];
      menu.open({ label, anchor, entries });
      return;
    }

    const canShare = allFiles && !readOnly && (caps?.shareTargets.length ?? 0) > 0;
    const shareReason = readOnly
      ? READ_ONLY_ARCHIVE
      : !allFiles
        ? "Las carpetas no se pueden compartir; comprímelas primero."
        : "No hay formas de compartir instaladas (correo o Bluetooth).";
    const ext = (e: Entry) => e.extension ?? "";
    const images = !readOnly && allFiles && items.every((e) => ROTATABLE.has(ext(e)));
    const wallpaper = !readOnly && !many && !entry.isDir && WALLPAPER.has(ext(entry)) && caps?.wallpaper === true;
    const allFavorite = items.every((e) => favorites.isFavorite(e.path));

    const entries: MenuEntry[] = [
      {
        kind: "actions",
        items: [
          { label: "Cortar", icon: <Cut20Regular />, title: readOnly ? READ_ONLY_ARCHIVE : "Cortar (Ctrl+X)", disabled: readOnly, onSelect: () => toClipboard("cut", sel) },
          { label: "Copiar", icon: <Copy20Regular />, title: "Copiar (Ctrl+C)", onSelect: () => toClipboard("copy", sel) },
          {
            label: "Cambiar nombre",
            icon: <Rename20Regular />,
            title: readOnly ? READ_ONLY_ARCHIVE : many ? "Elige un solo elemento para cambiarle el nombre" : "Cambiar nombre (F2)",
            disabled: many || readOnly,
            onSelect: () => startRename(sel),
          },
          {
            label: "Compartir",
            icon: <Share20Regular />,
            title: canShare ? "Compartir" : shareReason,
            disabled: !canShare,
            submenu: canShare ? shareSubmenu(paths) : undefined,
          },
          { label: "Eliminar", icon: <Delete20Regular />, title: readOnly ? READ_ONLY_ARCHIVE : "Eliminar (Supr)", disabled: readOnly, onSelect: () => void trashSelection(sel) },
        ],
      },
      { kind: "item", label: "Abrir", icon: <Open20Regular />, shortcut: "Entrar", onSelect: () => openSelection(sel) },
      ...((entry.isDir || archiveFile) && !many
        ? [
            {
              kind: "item" as const,
              label: "Abrir en una nueva pestaña",
              icon: <TabDesktopNewPage20Regular />,
              onSelect: () => openInNewTab(entry.isDir ? entry.path : archiveRoot(entry.path)),
            },
          ]
        : []),
      ...(entry.isDir && !many && !readOnly ? [terminalEntry(entry.path)] : []),
      ...(archiveFile
        ? [{ kind: "item" as const, label: "Extraer todo", icon: <FolderZip20Regular />, onSelect: () => void fileOps.extractAll(entry.path) }]
        : []),
      ...(allFiles
        ? [
            caps?.openWith === false
              ? {
                  kind: "item" as const,
                  label: "Abrir con",
                  icon: <Apps20Regular />,
                  disabled: true,
                  title: "«Abrir con» no está disponible en este sistema.",
                }
              : { kind: "item" as const, label: "Abrir con", icon: <Apps20Regular />, submenu: openWithSubmenu(items) },
            {
              kind: "item" as const,
              label: "Compartir con",
              icon: <Share20Regular />,
              disabled: !canShare,
              title: canShare ? undefined : shareReason,
              submenu: canShare ? shareSubmenu(paths) : undefined,
            },
          ]
        : []),
      ...(wallpaper
        ? [{ kind: "item" as const, label: "Establecer como fondo de escritorio", icon: <Wallpaper20Regular />, onSelect: () => setAsWallpaper(entry) }]
        : []),
      ...(images
        ? [
            { kind: "item" as const, label: "Rotar a la derecha", icon: <ArrowRotateClockwise20Regular />, onSelect: () => rotate(paths, true) },
            { kind: "item" as const, label: "Rotar a la izquierda", icon: <ArrowRotateCounterclockwise20Regular />, onSelect: () => rotate(paths, false) },
          ]
        : []),
      ...(!readOnly
        ? [
            {
              kind: "item" as const,
              label: allFavorite ? "Quitar de favoritos" : "Añadir a favoritos",
              icon: allFavorite ? <StarOff20Regular /> : <Star20Regular />,
              onSelect: () => toggleFavorites(items, allFavorite),
            },
            { kind: "item" as const, label: "Comprimir en", icon: <FolderZip20Regular />, submenu: compressSubmenu(items) },
          ]
        : []),
      ...(caps?.winrar.installed && !readOnly ? [{ kind: "item" as const, label: "WinRAR", icon: <FolderZip20Regular />, submenu: winrarSubmenu(entry, items) }] : []),
      { kind: "item", label: "Copiar como ruta", shortcut: "Ctrl+Mayús+C", onSelect: () => copyPaths(sel) },
      { kind: "item", label: "Propiedades", icon: <Info20Regular />, shortcut: "Alt+Entrar", onSelect: () => showProperties(sel) },
      { kind: "separator" },
      {
        kind: "item",
        label: "Mostrar más opciones",
        icon: <MoreHorizontal20Regular />,
        shortcut: "Mayús+F10",
        onSelect: () => showItemMenu(entry, point, true),
      },
    ];
    menu.open({ label, anchor, entries });
  };

  const showBackgroundMenu = (point: Point) => {
    setSelection(EMPTY_SELECTION);
    const locked = readOnly ? { disabled: true, title: READ_ONLY_ARCHIVE } : {};
    menu.open({
      label: "Opciones de la carpeta",
      anchor: { type: "point", ...point },
      entries: [
        { kind: "header", label: "Ver" },
        ...viewMenuEntries(prefs.viewMode, setViewMode, prefs.showHidden, toggleHidden),
        { kind: "separator" },
        { kind: "header", label: "Ordenar por" },
        ...sortMenuEntries(prefs.sort, setSort),
        { kind: "separator" },
        { kind: "item", label: "Actualizar", icon: <ArrowClockwise20Regular />, shortcut: "F5", onSelect: refresh },
        {
          kind: "item",
          label: "Pegar",
          icon: <ClipboardPaste20Regular />,
          shortcut: "Ctrl+V",
          disabled: !fileOps.canPaste || readOnly,
          title: readOnly ? READ_ONLY_ARCHIVE : undefined,
          onSelect: () => pasteInto(folderPath),
        },
        ...(currentArchive
          ? [{ kind: "item" as const, label: "Extraer todo", icon: <FolderZip20Regular />, onSelect: () => void fileOps.extractAll(currentArchive) }]
          : []),
        { kind: "separator" },
        { kind: "item", label: "Nueva carpeta", icon: <FolderAdd20Regular />, shortcut: "Ctrl+Mayús+N", ...locked, onSelect: actions.newFolder },
        { kind: "item", label: "Nuevo documento de texto", icon: <DocumentAdd20Regular />, ...locked, onSelect: actions.newTextFile },
        { kind: "separator" },
        ...(folderPath && !readOnly ? [terminalEntry(folderPath)] : []),
        { kind: "item", label: "Copiar como ruta", onSelect: () => copyPaths(EMPTY_SELECTION) },
        { kind: "item", label: "Propiedades", icon: <Info20Regular />, shortcut: "Alt+Entrar", onSelect: () => showProperties(EMPTY_SELECTION) },
      ],
    });
  };

  // --- atajos de teclado globales -------------------------------------------

  const onMouseNavigate = useEffectEvent((back: boolean) => {
    if (document.querySelector(".dialog-backdrop")) return; // con un diálogo abierto, nada se mueve detrás
    dispatch({ type: back ? "back" : "forward" });
  });

  // Una muesca de rueda da deltaY ≈ 100; un panel táctil manda muchos pasos
  // pequeños, que se suman hasta equivaler a una muesca.
  const wheelDelta = useRef(0);
  const onZoomWheel = useEffectEvent((e: WheelEvent) => {
    if (!listing || document.querySelector(".dialog-backdrop")) return;
    if (!(e.target as HTMLElement | null)?.closest(".content")) return;
    const pixels = e.deltaMode === WheelEvent.DOM_DELTA_LINE ? e.deltaY * 33 : e.deltaY;
    if (Math.sign(pixels) !== Math.sign(wheelDelta.current)) wheelDelta.current = 0;
    wheelDelta.current += pixels;
    if (Math.abs(wheelDelta.current) < 100) return;
    const bigger = wheelDelta.current < 0;
    wheelDelta.current = 0;
    setPrefs((p) => {
      const next = stepView(p, bigger);
      return next.viewMode === p.viewMode && next.iconSize === p.iconSize ? p : { ...p, ...next };
    });
  });

  const onGlobalKey = useEffectEvent((e: KeyboardEvent) => {
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key;
    const lower = key.toLowerCase();
    const typing = !!(e.target as HTMLElement | null)?.closest("input, textarea, [contenteditable='true']");
    const inFolder = listing !== null;

    if (e.altKey && key === "ArrowLeft") dispatch({ type: "back" });
    else if (e.altKey && key === "ArrowRight") dispatch({ type: "forward" });
    else if (e.altKey && key === "ArrowUp") goUp();
    else if (e.altKey && key === "Enter" && !typing && listing) showProperties();
    else if ((key === "ContextMenu" || (e.shiftKey && key === "F10")) && !typing && listing && selection.focus) {
      const focused = visible.find((item) => item.path === selection.focus);
      const element = document.querySelector(`[data-path="${CSS.escape(selection.focus)}"]`);
      if (focused && element) {
        const rect = element.getBoundingClientRect();
        showItemMenu(focused, { x: rect.left + 24, y: rect.top + rect.height / 2 });
      }
    }
    else if (key === "F5" || (ctrl && lower === "r")) refresh();
    else if ((ctrl && lower === "l") || (e.altKey && lower === "d")) setEditingAddress(true);
    else if ((ctrl && (lower === "f" || lower === "e")) || key === "F3") searchRef.current?.focus();
    else if (ctrl && lower === "t") dispatch({ type: "newTab" });
    else if (ctrl && lower === "w") closeTab(tabs.activeId);
    else if (ctrl && key === "Tab") dispatch({ type: "activateOffset", offset: e.shiftKey ? -1 : 1 });
    else if (ctrl && key === ",") setOptionsOpen(true);
    else if (typing) return;
    else if (key === "Backspace") dispatch({ type: "back" });
    else if (!inFolder) return;
    else if (ctrl && e.shiftKey && lower === "n") actions.newFolder();
    else if (ctrl && e.shiftKey && lower === "c") void copyPaths();
    else if (ctrl && e.shiftKey && VIEW_BY_DIGIT[e.code]) setViewMode(VIEW_BY_DIGIT[e.code]);
    else if (ctrl && !e.shiftKey && lower === "c") actions.copy();
    else if (ctrl && !e.shiftKey && lower === "x") actions.cut();
    else if (ctrl && !e.shiftKey && lower === "v") actions.paste();
    else if (key === "F2") actions.rename();
    else if (key === "Delete" && e.shiftKey) void deleteSelectionPermanently();
    else if (key === "Delete") actions.trash();
    else return;
    e.preventDefault();
  });

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => onGlobalKey(e);
    // Fuera de los campos de texto, el menú del navegador no tiene sentido en un explorador.
    const onContext = (e: MouseEvent) => {
      if (!(e.target as HTMLElement | null)?.closest("input, textarea")) e.preventDefault();
    };
    // Botones laterales del ratón (Atrás / Adelante). Se cancela también el
    // gesto del webview, que si no intentaría navegar por su propio historial.
    const onMouseButton = (e: MouseEvent) => {
      if (e.button !== 3 && e.button !== 4) return;
      e.preventDefault();
      if (e.type === "mouseup") onMouseNavigate(e.button === 3);
    };
    // Ctrl + rueda: cambia el tamaño de los iconos en lugar de hacer zoom a la página.
    const onWheel = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      onZoomWheel(e);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("contextmenu", onContext);
    window.addEventListener("mousedown", onMouseButton);
    window.addEventListener("mouseup", onMouseButton);
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("contextmenu", onContext);
      window.removeEventListener("mousedown", onMouseButton);
      window.removeEventListener("mouseup", onMouseButton);
      window.removeEventListener("wheel", onWheel);
    };
  }, []);

  // --- contenido ------------------------------------------------------------

  const cutPaths = useMemo(
    () => new Set(fileOps.clipboard?.mode === "cut" ? fileOps.clipboard.paths : []),
    [fileOps.clipboard],
  );

  let content;
  if (location === HOME) {
    content = (
      <HomeView
        onNavigate={navigate}
        onOpenInNewTab={openInNewTab}
        onOpenFavorite={(fav) => {
          if (fav.isDir) navigate(fav.path);
          else if (isArchiveFile({ isDir: false, extension: fav.extension, path: fav.path })) navigate(archiveRoot(fav.path));
          else api.openItem(fav.path).catch((e) => notify(errorMessage(e), "error"));
        }}
        onRevealFavorite={(fav) => {
          const parent = parentLocation(fav.path);
          if (!parent) return;
          navigate(parent);
          setPendingSelect([fav.path]);
        }}
      />
    );
  } else if (location === THIS_PC) {
    content = <ThisPcView onNavigate={navigate} onOpenInNewTab={openInNewTab} />;
  } else if (directory.error) {
    content = (
      <div className="content-message" role="alert">
        <ErrorCircle20Regular className="content-message-icon" />
        <p>{directory.error}</p>
        <button type="button" className="button" onClick={refresh}>
          Reintentar
        </button>
      </div>
    );
  } else if (listing) {
    const emptyMessage =
      visible.length > 0
        ? null
        : query
          ? "Ningún elemento coincide con la búsqueda."
          : listing.entries.length > 0
            ? "Esta carpeta solo contiene elementos ocultos."
            : "Esta carpeta está vacía.";
    content = (
      <FolderView
        key={`${tab.id}:${location}`}
        entries={visible}
        viewMode={prefs.viewMode}
        iconSize={prefs.iconSize}
        selection={selection}
        onSelection={setSelection}
        onOpenSelection={() => openSelection()}
        onOpenInNewTab={(entry) => openInNewTab(entry.path)}
        onItemMenu={showItemMenu}
        onBackgroundMenu={showBackgroundMenu}
        sort={prefs.sort}
        onSort={setSort}
        emptyMessage={emptyMessage}
        renaming={renaming}
        onRenameCommit={commitRename}
        onRenameCancel={() => setRenaming(null)}
        cutPaths={cutPaths}
        onDragOut={dragOut}
      />
    );
  }

  const selected = selectedEntries(selection);
  const selectionBytes = selected.some((e) => e.isDir)
    ? null
    : selected.reduce((sum, e) => sum + (e.size ?? 0), 0);
  const placesCount = (count: number) => (count === 0 && places.error ? null : count);
  const itemCount =
    location === HOME
      ? placesCount(places.knownFolders.length)
      : location === THIS_PC
        ? placesCount(places.drives.length)
        : listing
          ? visible.length
          : null;

  return (
    <div className="app">
      <TitleBar state={tabs} dispatch={dispatch} onCloseTab={closeTab} />
      <div className="toolbar-layer">
        <NavBar
          location={location}
          segments={listing?.segments ?? null}
          canBack={tab.index > 0}
          canForward={tab.index < tab.history.length - 1}
          canUp={!isVirtual(location)}
          onBack={() => dispatch({ type: "back" })}
          onForward={() => dispatch({ type: "forward" })}
          onUp={goUp}
          onRefresh={refresh}
          onNavigate={navigate}
          onSubmitAddress={submitAddress}
          editingAddress={editingAddress}
          setEditingAddress={setEditingAddress}
          query={query}
          onQueryChange={setQuery}
          searchRef={searchRef}
        />
        <CommandBar
          inFolder={listing !== null}
          selectionCount={selection.selected.size}
          canPaste={fileOps.canPaste}
          readOnly={readOnly}
          canExtract={archiveToExtract() !== null}
          actions={actions}
          viewMode={prefs.viewMode}
          onViewMode={setViewMode}
          sort={prefs.sort}
          onSort={setSort}
          showHidden={prefs.showHidden}
          onToggleHidden={toggleHidden}
          onSelectAll={() => setSelection((s) => selectAll(s, visiblePaths))}
          onSelectNone={() => setSelection(EMPTY_SELECTION)}
          onInvertSelection={() => setSelection((s) => invertSelection(s, visiblePaths))}
          onCopyPath={() => copyPaths()}
          onOptions={() => setOptionsOpen(true)}
          onProperties={() => showProperties()}
          share={toolbarShare()}
        />
      </div>
      <div className="workspace">
        <Sidebar location={location} onNavigate={navigate} onOpenInNewTab={openInNewTab} />
        <main className="content" aria-label={labelFor(location)} aria-busy={directory.loading}>
          {directory.loading && <div className="progress" role="progressbar" aria-label="Cargando carpeta" />}
          {content}
        </main>
      </div>
      {propertiesFor && (
        <PropertiesDialog items={propertiesFor} native={caps?.nativeProperties === true} onClose={() => setPropertiesFor(null)} />
      )}
      {optionsOpen && <OptionsDialog onClose={() => setOptionsOpen(false)} />}
      {addToArchive && (
        <AddToArchiveDialog
          defaultName={archiveBaseName(addToArchive)}
          canRar={caps?.winrar.compress === true}
          onClose={() => setAddToArchive(null)}
          onAccept={(name, format) => {
            compressTo(format, addToArchive, name);
            setAddToArchive(null);
          }}
        />
      )}
      {openWithFor && (
        <OpenWithDialog
          items={openWithFor}
          onClose={() => setOpenWithFor(null)}
          onError={(message) => notify(message, "error")}
          onDone={(message) => notify(message)}
        />
      )}
      <StatusBar
        itemCount={itemCount}
        selectionCount={selection.selected.size}
        selectionBytes={selection.selected.size ? selectionBytes : null}
        notice={
          listing && listing.unreadable > 0
            ? pluralize(listing.unreadable, "elemento no se pudo leer", "elementos no se pudieron leer")
            : null
        }
        viewMode={prefs.viewMode}
        onViewMode={listing ? setViewMode : null}
      />
    </div>
  );
}
