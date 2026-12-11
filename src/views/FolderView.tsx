import { ChevronDown12Regular, ChevronUp12Regular } from "@fluentui/react-icons";
import {
  memo,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type KeyboardEvent,
  type MouseEvent,
} from "react";
import { FileIcon } from "../components/FileIcon";
import { SORT_LABELS } from "../components/CommandBar";
import { useMarquee } from "../hooks/useMarquee";
import { typeInfo } from "../lib/fileTypes";
import { formatDate, formatSizeColumn } from "../lib/format";
import type { ViewMode } from "../lib/prefs";
import {
  clickSelect,
  EMPTY_SELECTION,
  focusIndex,
  selectAll,
  toggleFocused,
  type Selection,
} from "../lib/selection";
import type { SortKey, SortOrder } from "../lib/sorting";
import {
  forgetThumbnail,
  hasOwnIcon,
  loadFolderPreview,
  loadThumbnail,
  mayHaveFolderPreview,
  mayHaveThumbnail,
  type FolderPreview,
} from "../lib/thumbnails";
import type { Entry } from "../lib/types";

export interface Point {
  x: number;
  y: number;
}

interface FolderViewProps {
  entries: Entry[];
  viewMode: ViewMode;
  /** Lado de los iconos en las vistas de iconos (los del menú o los de Ctrl + rueda). */
  iconSize: number;
  selection: Selection;
  onSelection: (selection: Selection) => void;
  onOpenSelection: () => void;
  onOpenInNewTab: (entry: Entry) => void;
  /** `extended`: Mayús+clic derecho, menú completo directamente. */
  onItemMenu: (entry: Entry, point: Point, extended: boolean) => void;
  onBackgroundMenu: (point: Point) => void;
  sort: SortOrder;
  onSort: (sort: SortOrder) => void;
  emptyMessage: string | null;
  /** Ruta que se está renombrando en el sitio, si hay alguna. */
  renaming: string | null;
  /** Devuelve false si el nombre no se aceptó (el campo sigue abierto). */
  onRenameCommit: (entry: Entry, newName: string) => Promise<boolean>;
  onRenameCancel: () => void;
  /** Elementos cortados: se ven atenuados hasta que se pegan. */
  cutPaths: ReadonlySet<string>;
  /** Se empezaron a arrastrar estos elementos (en el orden de la vista) desde `at`. */
  onDragOut: (paths: string[], at: Point) => void;
}

/** Manejadores estables compartidos por todas las filas, para que `memo` funcione. */
interface ItemHandlers {
  mouseDown: (e: MouseEvent, entry: Entry) => void;
  doubleClick: (e: MouseEvent) => void;
  contextMenu: (e: MouseEvent, entry: Entry) => void;
  renameCommit: (entry: Entry, name: string) => Promise<boolean>;
  renameCancel: () => void;
}

interface ItemProps {
  entry: Entry;
  index: number;
  selected: boolean;
  focused: boolean;
  cut: boolean;
  renaming: boolean;
  handlers: ItemHandlers;
}

const COLUMNS: SortKey[] = ["name", "modified", "type", "size"];
/** Igual que la transición de `.thumb` en CSS. */
const THUMB_FADE_MS = 180;
const TYPE_AHEAD_RESET_MS = 800;

/** Píxeles que hay que mover el ratón con el botón pulsado para que sea un arrastre. */
const DRAG_THRESHOLD = 5;

/**
 * Tras pulsar sobre un elemento: si el ratón se mueve con el botón pulsado es un
 * arrastre (`onDrag`); si se suelta sin moverse, un clic (`onClick`).
 */
function watchDrag(down: MouseEvent, onClick: () => void, onDrag: (at: Point) => void) {
  const { clientX: x, clientY: y } = down;
  const stop = () => {
    window.removeEventListener("mousemove", move);
    window.removeEventListener("mouseup", up);
  };
  const move = (e: globalThis.MouseEvent) => {
    if ((e.buttons & 1) === 0) return stop();
    if (Math.hypot(e.clientX - x, e.clientY - y) < DRAG_THRESHOLD) return;
    stop();
    onDrag({ x: e.clientX, y: e.clientY });
  };
  const up = () => {
    stop();
    onClick();
  };
  window.addEventListener("mousemove", move);
  window.addEventListener("mouseup", up);
}

function tooltip(entry: Entry): string {
  const lines = [`Tipo: ${typeInfo(entry).description}`];
  if (entry.size !== null) lines.push(`Tamaño: ${formatSizeColumn(entry.size)}`);
  if (entry.modified !== null) lines.push(`Fecha de modificación: ${formatDate(entry.modified)}`);
  return `${entry.name}\n${lines.join("\n")}`;
}

function itemClass(base: string, { selected, focused, cut, entry }: ItemProps): string {
  return [base, selected && "is-selected", focused && "is-focused", entry.hidden && "is-hidden", cut && "is-cut"]
    .filter(Boolean)
    .join(" ");
}

function commonAttributes(props: ItemProps) {
  const { entry, index, handlers } = props;
  return {
    role: "option" as const,
    "aria-selected": props.selected,
    "data-index": index,
    "data-path": entry.path,
    "data-dir": entry.isDir || undefined,
    title: props.renaming ? undefined : tooltip(entry),
    onMouseDown: (e: MouseEvent) => handlers.mouseDown(e, entry),
    onDoubleClick: handlers.doubleClick,
    onContextMenu: (e: MouseEvent) => handlers.contextMenu(e, entry),
  };
}

const DetailsRow = memo(function DetailsRow(props: ItemProps) {
  const { entry, handlers } = props;
  return (
    <div className={itemClass("row", props)} {...commonAttributes(props)}>
      <span className="cell cell--name">
        {/* También en Detalles: miniatura de fotos y vídeos e icono propio de los programas. */}
        {mayHaveThumbnail(entry) ? (
          <ItemIcon entry={entry} size={18} />
        ) : (
          <FileIcon isDir={entry.isDir} extension={entry.extension} isSymlink={entry.isSymlink} size={18} />
        )}
        {props.renaming ? (
          <RenameInput entry={entry} onCommit={handlers.renameCommit} onCancel={handlers.renameCancel} />
        ) : (
          <span className="cell-text">{entry.name}</span>
        )}
      </span>
      <span className="cell cell--modified">{formatDate(entry.modified)}</span>
      <span className="cell cell--type">{typeInfo(entry).description}</span>
      <span className="cell cell--size">{formatSizeColumn(entry.size)}</span>
    </div>
  );
});

const Tile = memo(function Tile(props: ItemProps & { size: number; showFullName: boolean }) {
  const { entry, handlers } = props;
  return (
    <div className={itemClass(`tile${props.showFullName ? " has-full-name" : ""}`, props)} {...commonAttributes(props)}>
      {mayHaveFolderPreview(entry, props.size) ? (
        <FolderPreviewIcon entry={entry} size={props.size} />
      ) : (
        <ItemIcon entry={entry} size={props.size} />
      )}
      {props.renaming ? (
        <RenameInput entry={entry} onCommit={handlers.renameCommit} onCancel={handlers.renameCancel} />
      ) : (
        <span className="tile-name">{entry.name}</span>
      )}
      {/* Nombre completo del elemento enfocado: se despliega encima de la fila
          siguiente en lugar de agrandar el mosaico y mover toda la cuadrícula. */}
      {props.showFullName && !props.renaming && (
        <span className="tile-name-full" aria-hidden>
          {entry.name}
        </span>
      )}
    </div>
  );
});

/** Contenido de una carpeta en vista Detalles o en una de las vistas de iconos. */
export function FolderView(props: FolderViewProps) {
  const { entries, viewMode, selection, onSelection } = props;
  const listRef = useRef<HTMLDivElement>(null);
  const typeAhead = useRef({ text: "", at: 0 });
  const paths = useMemo(() => entries.map((e) => e.path), [entries]);
  const marquee = useMarquee(listRef, selection, onSelection);
  const iconView = viewMode !== "details";

  // Al entrar en una carpeta el foco va a la lista para usar el teclado enseguida.
  useEffect(() => {
    listRef.current?.focus({ preventScroll: true });
  }, []);

  // Al terminar de renombrar, el foco vuelve a la lista.
  const wasRenaming = useRef(false);
  useEffect(() => {
    if (wasRenaming.current && !props.renaming) listRef.current?.focus({ preventScroll: true });
    wasRenaming.current = props.renaming !== null;
  }, [props.renaming]);

  useEffect(() => {
    if (!selection.focus) return;
    const index = paths.indexOf(selection.focus);
    listRef.current?.querySelector(`[data-index="${index}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selection.focus]);

  const columnsInGrid = () => {
    const list = listRef.current;
    if (!list || !iconView) return 1;
    return Math.max(1, getComputedStyle(list).gridTemplateColumns.split(" ").filter(Boolean).length);
  };

  // Las filas reciben siempre los mismos manejadores; estos leen el estado más
  // reciente a través de una referencia.
  const latest = useRef({ props, selection, paths });
  useLayoutEffect(() => {
    latest.current = { props, selection, paths };
  });
  const handlers = useMemo<ItemHandlers>(
    () => ({
      mouseDown: (e, entry) => {
        const { props: p, selection: sel, paths: all } = latest.current;
        if (e.button === 1 && entry.isDir) {
          e.preventDefault();
          p.onOpenInNewTab(entry);
          return;
        }
        if (e.button !== 0) return;
        const mods = { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey };
        // Pulsar sobre algo ya seleccionado no deshace la selección todavía: puede
        // ser el comienzo de un arrastre de todo lo seleccionado (como en el Explorador).
        const keep = !mods.ctrl && !mods.shift && sel.selected.has(entry.path);
        if (!keep) p.onSelection(clickSelect(sel, all, entry.path, mods));
        watchDrag(e, () => {
          if (keep) {
            const now = latest.current;
            now.props.onSelection(clickSelect(now.selection, now.paths, entry.path, mods));
          }
        }, (at) => {
          const now = latest.current;
          const dragged = now.selection.selected.has(entry.path)
            ? now.paths.filter((path) => now.selection.selected.has(path))
            : [entry.path];
          now.props.onDragOut(dragged, at);
        });
      },
      doubleClick: (e) => {
        if (e.button === 0 && !e.ctrlKey && !e.shiftKey) latest.current.props.onOpenSelection();
      },
      contextMenu: (e, entry) => {
        e.preventDefault();
        e.stopPropagation();
        latest.current.props.onItemMenu(entry, { x: e.clientX, y: e.clientY }, e.shiftKey);
      },
      renameCommit: (entry, name) => latest.current.props.onRenameCommit(entry, name),
      renameCancel: () => latest.current.props.onRenameCancel(),
    }),
    [],
  );

  // Clic en una zona vacía: quita la selección y empieza el rectángulo.
  const onBackgroundMouseDown = (e: MouseEvent) => {
    const target = e.target as HTMLElement;
    if (e.button !== 0 || target.closest('[role="option"], .details-header, .rename-input')) return;
    if (!listRef.current?.contains(target)) return;
    if (!marquee.begin(e)) return; // Barra de desplazamiento.
    e.preventDefault();
    listRef.current?.focus({ preventScroll: true });
    if (!e.ctrlKey && !e.metaKey && !e.shiftKey) onSelection(EMPTY_SELECTION);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const ctrl = e.ctrlKey || e.metaKey;
    const mods = { ctrl, shift: e.shiftKey };
    const current = selection.focus ? paths.indexOf(selection.focus) : -1;
    const cols = columnsInGrid();
    const page = Math.max(1, Math.floor((listRef.current?.clientHeight ?? 400) / 28) - 1);
    const move = (index: number) => onSelection(focusIndex(selection, paths, index, mods));

    switch (e.key) {
      case "ArrowDown":
        move(current < 0 ? 0 : current + cols);
        break;
      case "ArrowUp":
        move(current < 0 ? 0 : current - cols);
        break;
      case "ArrowRight":
        if (!iconView) return;
        move(current + 1);
        break;
      case "ArrowLeft":
        if (!iconView) return;
        move(Math.max(0, current - 1));
        break;
      case "Home":
        move(0);
        break;
      case "End":
        move(paths.length - 1);
        break;
      case "PageDown":
        move(current + page * cols);
        break;
      case "PageUp":
        move(current - page * cols);
        break;
      case "Enter":
        if (e.altKey) return; // Alt+Entrar: Propiedades (fase 3).
        props.onOpenSelection();
        break;
      case "Escape":
        if (selection.selected.size === 0) return;
        onSelection(EMPTY_SELECTION);
        break;
      case " ":
        if (!ctrl) return;
        onSelection(toggleFocused(selection));
        break;
      default:
        if (ctrl && e.key.toLowerCase() === "a") {
          onSelection(selectAll(selection, paths));
          break;
        }
        // Escribir las primeras letras salta al elemento, como en el Explorador.
        if (e.key.length === 1 && !ctrl && !e.altKey) {
          const now = Date.now();
          const state = typeAhead.current;
          state.text = now - state.at > TYPE_AHEAD_RESET_MS ? e.key : state.text + e.key;
          state.at = now;
          const needle = state.text.toLocaleLowerCase("es");
          const start = state.text.length === 1 ? current + 1 : Math.max(current, 0);
          const ordered = [...entries.slice(start), ...entries.slice(0, start)];
          const hit = ordered.find((entry) => entry.name.toLocaleLowerCase("es").startsWith(needle));
          if (hit) onSelection(focusIndex(selection, paths, paths.indexOf(hit.path), { ctrl: false, shift: false }));
          break;
        }
        return;
    }
    e.preventDefault();
  };

  const itemProps = (entry: Entry, index: number): ItemProps => ({
    entry,
    index,
    selected: selection.selected.has(entry.path),
    focused: selection.focus === entry.path,
    cut: props.cutPaths.has(entry.path),
    renaming: props.renaming === entry.path,
    handlers,
  });

  const listProps = {
    ref: listRef,
    role: "listbox" as const,
    "aria-multiselectable": true,
    "aria-label": "Elementos de la carpeta",
    tabIndex: 0,
    onKeyDown,
  };

  const marqueeBox = <div ref={marquee.boxRef} className="marquee" hidden />;
  const empty = props.emptyMessage && <div className="folder-empty">{props.emptyMessage}</div>;
  const backgroundHandlers = {
    onMouseDown: onBackgroundMouseDown,
    onContextMenu: (e: MouseEvent) => {
      e.preventDefault();
      props.onBackgroundMenu({ x: e.clientX, y: e.clientY });
    },
  };

  if (viewMode !== "details") {
    const size = props.iconSize;
    const single = selection.selected.size === 1;
    return (
      <div
        className={`folder folder--icons folder--${viewMode}`}
        style={{ "--icon-size": `${size}px` } as CSSProperties}
        {...backgroundHandlers}
      >
        {/* El ancho de cada hueco crece con el icono; con los iconos pequeños no baja de 104 px para el nombre. */}
        <div className="icons" style={{ "--tile-width": `${Math.max(104, size + 32)}px` } as CSSProperties} {...listProps}>
          {entries.map((entry, i) => {
            const item = itemProps(entry, i);
            return (
              <Tile key={entry.path} {...item} size={size} showFullName={single && item.selected && item.focused} />
            );
          })}
          {marqueeBox}
        </div>
        {empty}
      </div>
    );
  }

  return (
    <div className="folder folder--details" {...backgroundHandlers}>
      <div className="details-header" role="row">
        {COLUMNS.map((key) => {
          const active = props.sort.key === key;
          return (
            <button
              key={key}
              type="button"
              role="columnheader"
              className={`details-column details-column--${key}${active ? " is-active" : ""}`}
              aria-sort={active ? (props.sort.direction === "asc" ? "ascending" : "descending") : "none"}
              onClick={() =>
                props.onSort({
                  key,
                  direction: active && props.sort.direction === "asc" ? "desc" : "asc",
                })
              }
            >
              <span>{SORT_LABELS[key]}</span>
              {active && (props.sort.direction === "asc" ? <ChevronUp12Regular /> : <ChevronDown12Regular />)}
            </button>
          );
        })}
      </div>
      <div className="details-body" {...listProps}>
        {entries.map((entry, i) => (
          <DetailsRow key={entry.path} {...itemProps(entry, i)} />
        ))}
        {marqueeBox}
      </div>
      {empty}
    </div>
  );
}

/** Carpeta con lo que contiene asomando (miniaturas o una hoja), como en Windows 11. */
const FolderPreviewIcon = memo(function FolderPreviewIcon({ entry, size }: { entry: Entry; size: number }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [preview, setPreview] = useState<FolderPreview | null>(null);

  useEffect(() => {
    setPreview(null);
    const el = ref.current;
    if (!el) return;
    let cancelled = false;
    // Como las miniaturas: solo se pide cuando la carpeta está (casi) a la vista.
    const observer = new IntersectionObserver(
      (records) => {
        if (!records.some((r) => r.isIntersecting)) return;
        observer.disconnect();
        loadFolderPreview(entry, () => !cancelled).then((found) => {
          if (!cancelled) setPreview(found);
        });
      },
      { rootMargin: "300px" },
    );
    observer.observe(el);
    return () => {
      cancelled = true;
      observer.disconnect();
    };
  }, [entry.path, entry.modified]);

  return (
    <span ref={ref} className="item-icon" style={{ width: size, height: size }}>
      <FileIcon isDir isSymlink={entry.isSymlink} size={size} preview={preview} />
    </span>
  );
});

/** Miniatura real si el sistema puede generarla; si no, el icono del tipo. */
const ItemIcon = memo(function ItemIcon({ entry, size }: { entry: Entry; size: number }) {
  const ref = useRef<HTMLSpanElement>(null);
  const [src, setSrc] = useState<string | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [settled, setSettled] = useState(false);
  const wanted = mayHaveThumbnail(entry);
  const ownIcon = hasOwnIcon(entry);

  useEffect(() => {
    setSrc(null);
    setLoaded(false);
    setSettled(false);
    const el = ref.current;
    if (!wanted || !el) return;
    let cancelled = false;
    // Solo se pide cuando el elemento está (casi) a la vista.
    const observer = new IntersectionObserver(
      (records) => {
        if (!records.some((r) => r.isIntersecting)) return;
        observer.disconnect();
        loadThumbnail(entry, () => !cancelled).then((url) => {
          if (!cancelled) setSrc(url);
        });
      },
      { rootMargin: "300px" },
    );
    observer.observe(el);
    return () => {
      cancelled = true;
      observer.disconnect();
    };
  }, [wanted, entry.path, entry.modified]);

  return (
    <span ref={ref} className="item-icon" style={{ width: size, height: size }}>
      {/* Fundido cruzado: el icono del tipo se desvanece mientras aparece la miniatura,
          y se retira cuando el fundido ha terminado. */}
      {!settled && (
        <span className={`item-icon-fallback${loaded ? " is-leaving" : ""}`}>
          <FileIcon isDir={entry.isDir} extension={entry.extension} isSymlink={entry.isSymlink} size={size} />
        </span>
      )}
      {src && (
        <img
          className={`thumb${ownIcon ? " thumb--icon" : ""}${loaded ? " is-loaded" : ""}`}
          src={src}
          alt=""
          draggable={false}
          decoding="async"
          onLoad={() => {
            setLoaded(true);
            window.setTimeout(() => setSettled(true), THUMB_FADE_MS + 40);
          }}
          onError={() => {
            forgetThumbnail(entry);
            setSrc(null);
            setLoaded(false);
            setSettled(false);
          }}
        />
      )}
    </span>
  );
});

/** Campo de nombre en el sitio. Selecciona el nombre sin la extensión, como el Explorador. */
function RenameInput({
  entry,
  onCommit,
  onCancel,
}: {
  entry: Entry;
  onCommit: (entry: Entry, name: string) => Promise<boolean>;
  onCancel: () => void;
}) {
  const ref = useRef<HTMLInputElement>(null);
  const [value, setValue] = useState(entry.name);
  const busy = useRef(false);
  const finished = useRef(false);

  useEffect(() => {
    const input = ref.current;
    if (!input) return;
    input.focus();
    const dot = entry.isDir ? -1 : entry.name.lastIndexOf(".");
    input.setSelectionRange(0, dot > 0 ? dot : entry.name.length);
  }, [entry.isDir, entry.name]);

  const cancel = () => {
    finished.current = true;
    onCancel();
  };

  const commit = async () => {
    if (busy.current || finished.current) return;
    const name = value.trim();
    if (!name || name === entry.name) return cancel();
    busy.current = true;
    const ok = await onCommit(entry, name);
    busy.current = false;
    if (ok) {
      finished.current = true;
    } else {
      ref.current?.focus();
      ref.current?.select();
    }
  };

  return (
    <input
      ref={ref}
      className="rename-input"
      value={value}
      aria-label={`Nuevo nombre para ${entry.name}`}
      spellCheck={false}
      onChange={(e) => setValue(e.target.value)}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Enter") {
          e.preventDefault();
          void commit();
        } else if (e.key === "Escape") {
          e.preventDefault();
          cancel();
        }
      }}
      onBlur={() => void commit()}
      onMouseDown={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      onContextMenu={(e) => e.stopPropagation()}
    />
  );
}
