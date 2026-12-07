import { Checkmark16Regular, ChevronRight12Regular } from "@fluentui/react-icons";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode,
} from "react";

/** Submenú fijo o que se carga al abrirlo (p. ej. las aplicaciones de «Abrir con»). */
export type Submenu = MenuEntry[] | (() => Promise<MenuEntry[]>);

/** Botón de la barra de acciones rápidas (icono arriba del menú). */
export interface MenuAction {
  label: string;
  icon: ReactNode;
  disabled?: boolean;
  title?: string;
  onSelect?: () => void;
  submenu?: Submenu;
}

export type MenuEntry =
  | {
      kind: "item";
      label: string;
      icon?: ReactNode;
      shortcut?: string;
      disabled?: boolean;
      /** Definido = elemento marcable (con o sin la marca). */
      checked?: boolean;
      title?: string;
      onSelect?: () => void;
      submenu?: Submenu;
    }
  | { kind: "separator" }
  | { kind: "header"; label: string }
  | { kind: "actions"; items: MenuAction[] };

export type MenuAnchor =
  | { type: "point"; x: number; y: number }
  | { type: "below"; rect: DOMRect }
  /** Submenú: a la derecha del elemento (o a la izquierda si no cabe). */
  | { type: "side"; rect: DOMRect };

export interface MenuRequest {
  entries: MenuEntry[];
  anchor: MenuAnchor;
  label: string;
  /** Botón que abrió el menú: pulsarlo de nuevo lo cierra en vez de reabrirlo. */
  owner?: HTMLElement | null;
}

interface MenuApi {
  open: (request: MenuRequest) => void;
  toggle: (request: MenuRequest) => void;
  close: () => void;
}

const MenuContext = createContext<MenuApi | null>(null);

/** Solo hay un menú abierto a la vez, como en el sistema. */
export function MenuProvider({ children }: { children: ReactNode }) {
  const [menu, setMenu] = useState<(MenuRequest & { id: number }) | null>(null);
  const nextId = useRef(0);

  const close = useCallback(() => setMenu(null), []);
  const open = useCallback((request: MenuRequest) => {
    nextId.current += 1;
    setMenu({ ...request, id: nextId.current });
  }, []);
  const toggle = useCallback(
    (request: MenuRequest) => {
      setMenu((current) => {
        if (current && request.owner && current.owner === request.owner) return null;
        nextId.current += 1;
        return { ...request, id: nextId.current };
      });
    },
    [],
  );

  const api = useMemo(() => ({ open, toggle, close }), [open, toggle, close]);

  return (
    <MenuContext.Provider value={api}>
      {children}
      {menu && <MenuPopup key={menu.id} {...menu} onClose={close} />}
    </MenuContext.Provider>
  );
}

export function useMenu(): MenuApi {
  const api = useContext(MenuContext);
  if (!api) throw new Error("useMenu debe usarse dentro de <MenuProvider>");
  return api;
}

const ITEM_SELECTOR = '[role^="menuitem"]:not([aria-disabled="true"])';
const MARGIN = 4;
/** Retardo al pasar el ratón antes de abrir o cerrar un submenú. */
const HOVER_DELAY_MS = 140;

function clamp(value: number, min: number, max: number) {
  return Math.max(min, Math.min(value, max));
}

interface OpenSubmenu {
  key: string;
  label: string;
  anchor: MenuAnchor;
  /** null mientras se carga. */
  entries: MenuEntry[] | null;
  /** Elemento del menú principal que lo abrió, para devolverle el foco. */
  owner: HTMLElement;
  focusFirst: boolean;
}

const LOADING: MenuEntry[] = [{ kind: "header", label: "Cargando…" }];

/**
 * Menú abierto: un panel principal y, como mucho, un submenú. Ambos viven
 * dentro de la misma capa para que un clic en cualquiera no cuente como «fuera».
 */
function MenuPopup({ entries, anchor, label, owner, onClose }: MenuRequest & { onClose: () => void }) {
  const layerRef = useRef<HTMLDivElement>(null);
  const [sub, setSub] = useState<OpenSubmenu | null>(null);
  const hoverTimer = useRef<number | undefined>(undefined);
  const subRef = useRef(sub);
  subRef.current = sub;

  const closeSub = useCallback((refocus: boolean) => {
    const current = subRef.current;
    setSub(null);
    if (refocus) current?.owner.focus();
  }, []);

  const openSub = useCallback(
    (key: string, subLabel: string, submenu: Submenu, from: HTMLElement, side: MenuAnchor["type"], focusFirst: boolean) => {
      if (subRef.current?.key === key) {
        if (focusFirst) setSub({ ...subRef.current, focusFirst: true });
        return;
      }
      const rect = from.getBoundingClientRect();
      const anchorFor: MenuAnchor = side === "below" ? { type: "below", rect } : { type: "side", rect };
      const ready = Array.isArray(submenu) ? submenu : null;
      setSub({ key, label: subLabel, anchor: anchorFor, entries: ready, owner: from, focusFirst });
      if (!ready) {
        (submenu as () => Promise<MenuEntry[]>)().then(
          (loaded) => setSub((current) => (current?.key === key ? { ...current, entries: loaded } : current)),
          () =>
            setSub((current) =>
              current?.key === key
                ? { ...current, entries: [{ kind: "item", label: "No se pudo cargar la lista", disabled: true }] }
                : current,
            ),
        );
      }
    },
    [],
  );

  const scheduleHover = (action: () => void) => {
    window.clearTimeout(hoverTimer.current);
    hoverTimer.current = window.setTimeout(action, HOVER_DELAY_MS);
  };
  useEffect(() => () => window.clearTimeout(hoverTimer.current), []);

  useEffect(() => {
    const onPointer = (e: PointerEvent) => {
      const target = e.target as Node;
      if (layerRef.current?.contains(target) || owner?.contains(target)) return;
      onClose();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.preventDefault();
      e.stopPropagation();
      // Escape cierra primero el submenú y después el menú.
      if (subRef.current) {
        closeSub(true);
        return;
      }
      onClose();
      owner?.focus();
    };
    window.addEventListener("pointerdown", onPointer, true);
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("pointerdown", onPointer, true);
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
    };
  }, [owner, onClose, closeSub]);

  const select = (onSelect?: () => void) => {
    onClose();
    onSelect?.();
  };

  return (
    <div ref={layerRef} className="menu-layer">
      <MenuPanel
        entries={entries}
        anchor={anchor}
        label={label}
        autoFocus
        activeKey={sub?.key ?? null}
        onSelect={select}
        onSubmenu={(key, subLabel, submenu, from, side, viaKeyboard) => {
          window.clearTimeout(hoverTimer.current);
          openSub(key, subLabel, submenu, from, side, viaKeyboard);
        }}
        onHover={(key, subLabel, submenu, from) => {
          if (submenu && from && key) scheduleHover(() => openSub(key, subLabel, submenu, from, "side", false));
          else if (subRef.current) scheduleHover(() => closeSub(false));
          else window.clearTimeout(hoverTimer.current);
        }}
      />
      {sub && (
        <MenuPanel
          key={sub.key}
          entries={sub.entries ?? LOADING}
          anchor={sub.anchor}
          label={sub.label}
          autoFocus={sub.focusFirst}
          activeKey={null}
          onSelect={select}
          onBack={() => closeSub(true)}
          onHover={() => window.clearTimeout(hoverTimer.current)}
        />
      )}
    </div>
  );
}

interface MenuPanelProps {
  entries: MenuEntry[];
  anchor: MenuAnchor;
  label: string;
  autoFocus: boolean;
  /** Clave del elemento cuyo submenú está abierto (se ve resaltado). */
  activeKey: string | null;
  onSelect: (onSelect?: () => void) => void;
  onSubmenu?: (key: string, label: string, submenu: Submenu, from: HTMLElement, side: MenuAnchor["type"], viaKeyboard: boolean) => void;
  onHover?: (key: string | null, label: string, submenu: Submenu | undefined, from: HTMLElement | null) => void;
  /** Solo en submenús: flecha izquierda vuelve al menú principal. */
  onBack?: () => void;
}

function MenuPanel({ entries, anchor, label, autoFocus, activeKey, onSelect, onSubmenu, onHover, onBack }: MenuPanelProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [position, setPosition] = useState<{ left: number; top: number; origin: string } | null>(null);
  const hasChecks = entries.some((e) => e.kind === "item" && e.checked !== undefined);

  // Coloca el panel junto al cursor, al botón o al elemento padre sin salirse de la ventana.
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    let left: number;
    let top: number;
    let anchorX: number;
    let anchorY: number;
    if (anchor.type === "point") {
      left = anchor.x + width > vw - MARGIN ? anchor.x - width : anchor.x;
      top = anchor.y + height > vh - MARGIN ? anchor.y - height : anchor.y;
      anchorX = anchor.x;
      anchorY = anchor.y;
    } else if (anchor.type === "below") {
      const r = anchor.rect;
      left = r.left + width > vw - MARGIN ? r.right - width : r.left;
      top = r.bottom + 2 + height > vh - MARGIN ? r.top - height - 2 : r.bottom + 2;
      anchorX = r.left + r.width / 2;
      anchorY = top >= r.bottom ? r.bottom : r.top;
    } else {
      const r = anchor.rect;
      const fitsRight = r.right - 2 + width <= vw - MARGIN;
      left = fitsRight ? r.right - 2 : r.left - width + 2;
      top = r.top - 5;
      anchorX = fitsRight ? r.right : r.left;
      anchorY = r.top + r.height / 2;
    }
    left = clamp(left, MARGIN, vw - width - MARGIN);
    top = clamp(top, MARGIN, vh - height - MARGIN);
    // El panel crece desde donde se abrió: el cursor, el botón o el elemento padre.
    const origin = `${clamp(anchorX - left, 0, width)}px ${clamp(anchorY - top, 0, height)}px`;
    setPosition({ left, top, origin });
  }, [anchor, entries]);

  useEffect(() => {
    if (autoFocus && position) ref.current?.querySelector<HTMLElement>(ITEM_SELECTOR)?.focus();
  }, [autoFocus, position !== null, entries]);

  const onKeyDown = (e: ReactKeyboardEvent) => {
    const items = Array.from(ref.current?.querySelectorAll<HTMLElement>(ITEM_SELECTOR) ?? []);
    const active = document.activeElement as HTMLElement;
    const index = items.indexOf(active);
    const focus = (i: number) => items.length && items[(i + items.length) % items.length].focus();
    switch (e.key) {
      case "ArrowDown":
        focus(index + 1);
        break;
      case "ArrowUp":
        focus(index - 1);
        break;
      case "Home":
        focus(0);
        break;
      case "End":
        focus(items.length - 1);
        break;
      case "ArrowRight":
        // Dentro de la barra de acciones, las flechas laterales recorren los botones.
        if (active?.closest(".menu-actions")) focus(index + 1);
        else if (active?.dataset.submenu) active.click();
        else return;
        break;
      case "ArrowLeft":
        if (active?.closest(".menu-actions")) focus(index - 1);
        else if (onBack) onBack();
        else return;
        break;
      case "Tab":
        break;
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
  };

  const activate = (
    key: string,
    entryLabel: string,
    disabled: boolean | undefined,
    submenu: Submenu | undefined,
    onSelectEntry: (() => void) | undefined,
    from: HTMLElement,
    side: MenuAnchor["type"],
    viaKeyboard: boolean,
  ) => {
    if (disabled) return;
    if (submenu) onSubmenu?.(key, entryLabel, submenu, from, side, viaKeyboard);
    else onSelect(onSelectEntry);
  };

  return (
    <div
      ref={ref}
      role="menu"
      aria-label={label}
      className={`menu${hasChecks ? " menu--checks" : ""}`}
      style={{
        left: position?.left ?? 0,
        top: position?.top ?? 0,
        visibility: position ? "visible" : "hidden",
        transformOrigin: position?.origin,
      }}
      onKeyDown={onKeyDown}
      onContextMenu={(e) => e.preventDefault()}
    >
      {entries.map((entry, i) => {
        const key = String(i);
        if (entry.kind === "separator") return <div key={key} role="separator" className="menu-separator" />;
        if (entry.kind === "header")
          return (
            <div key={key} role="presentation" className="menu-header">
              {entry.label}
            </div>
          );
        if (entry.kind === "actions")
          return (
            <div key={key} className="menu-actions" role="group" aria-label="Acciones rápidas">
              {entry.items.map((action, j) => {
                const actionKey = `${key}.${j}`;
                return (
                  <button
                    key={actionKey}
                    type="button"
                    tabIndex={-1}
                    role="menuitem"
                    aria-label={action.label}
                    aria-disabled={action.disabled || undefined}
                    aria-haspopup={action.submenu ? "menu" : undefined}
                    aria-expanded={action.submenu ? activeKey === actionKey : undefined}
                    title={action.title ?? action.label}
                    className={`menu-action${activeKey === actionKey ? " is-open" : ""}`}
                    onMouseEnter={() => onHover?.(null, action.label, undefined, null)}
                    onClick={(e) =>
                      activate(actionKey, action.label, action.disabled, action.submenu, action.onSelect, e.currentTarget, "below", e.detail === 0)
                    }
                  >
                    {action.icon}
                  </button>
                );
              })}
            </div>
          );
        return (
          <button
            key={key}
            type="button"
            tabIndex={-1}
            role={entry.checked === undefined ? "menuitem" : "menuitemcheckbox"}
            aria-checked={entry.checked}
            aria-disabled={entry.disabled || undefined}
            aria-haspopup={entry.submenu ? "menu" : undefined}
            aria-expanded={entry.submenu ? activeKey === key : undefined}
            data-submenu={entry.submenu ? "true" : undefined}
            title={entry.title}
            className={`menu-item${activeKey === key ? " is-open" : ""}`}
            onMouseEnter={(e) => onHover?.(key, entry.label, entry.disabled ? undefined : entry.submenu, e.currentTarget)}
            onClick={(e) =>
              activate(key, entry.label, entry.disabled, entry.submenu, entry.onSelect, e.currentTarget, "side", e.detail === 0)
            }
          >
            {hasChecks && (
              <span className="menu-check" aria-hidden>
                {entry.checked && <Checkmark16Regular />}
              </span>
            )}
            <span className="menu-icon" aria-hidden>
              {entry.icon}
            </span>
            <span className="menu-label">{entry.label}</span>
            {entry.shortcut && <span className="menu-shortcut">{entry.shortcut}</span>}
            {entry.submenu && <ChevronRight12Regular className="menu-chevron" aria-hidden />}
          </button>
        );
      })}
    </div>
  );
}
