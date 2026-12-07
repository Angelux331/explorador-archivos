import type { SortOrder } from "./sorting";
import type { Location } from "./locations";

export const VIEW_MODES = ["xlarge", "large", "medium", "details"] as const;
export type ViewMode = (typeof VIEW_MODES)[number];

/** Lado del icono o miniatura, en píxeles, de cada vista de iconos. */
export const ICON_SIZES: Record<Exclude<ViewMode, "details">, number> = {
  xlarge: 192,
  large: 96,
  medium: 48,
};

/**
 * Tamaños por los que pasa Ctrl + rueda, como en el Explorador: muchos más que
 * los tres del menú Ver, que siguen siendo los de siempre (48, 96 y 192).
 */
export const ICON_STEPS = [32, 40, 48, 56, 64, 72, 80, 96, 112, 128, 144, 160, 192, 224, 256] as const;
const MIN_ICON = ICON_STEPS[0];
const MAX_ICON = ICON_STEPS[ICON_STEPS.length - 1];

/** Qué opción del menú Ver queda marcada para un tamaño cualquiera. */
export function modeForSize(size: number): Exclude<ViewMode, "details"> {
  return size < 72 ? "medium" : size < 144 ? "large" : "xlarge";
}

export interface ViewState {
  viewMode: ViewMode;
  /** Lado de los iconos en las vistas de iconos, en píxeles. */
  iconSize: number;
}

/**
 * Un paso de Ctrl + rueda: hacia arriba los iconos crecen, hacia abajo
 * encogen; por debajo del más pequeño está Detalles y por encima del más
 * grande se queda donde está.
 */
export function stepView(view: ViewState, bigger: boolean): ViewState {
  if (view.viewMode === "details") {
    return bigger ? { viewMode: modeForSize(MIN_ICON), iconSize: MIN_ICON } : view;
  }
  const size = view.iconSize;
  const next = bigger ? ICON_STEPS.find((s) => s > size) : [...ICON_STEPS].reverse().find((s) => s < size);
  if (next === undefined) return bigger ? view : { viewMode: "details", iconSize: size };
  return { viewMode: modeForSize(next), iconSize: next };
}

/** El tamaño de los iconos al elegir una vista desde el menú. */
export function viewFromMenu(current: ViewState, viewMode: ViewMode): ViewState {
  return { viewMode, iconSize: viewMode === "details" ? current.iconSize : ICON_SIZES[viewMode] };
}

export interface Preferences {
  viewMode: ViewMode;
  /** Tamaño de los iconos (los del menú o cualquiera de Ctrl + rueda). */
  iconSize: number;
  sort: SortOrder;
  showHidden: boolean;
}

export interface SavedTabs {
  locations: Location[];
  activeIndex: number;
}

const PREFS_KEY = "explorador.preferencias";
const TABS_KEY = "explorador.pestanas";

export const DEFAULT_PREFS: Preferences = {
  viewMode: "details",
  iconSize: ICON_SIZES.large,
  sort: { key: "name", direction: "asc" },
  showHidden: false,
};

// localStorage puede no estar disponible o estar vacío: la app arranca igual
// con los valores por defecto.
function read<T>(key: string): Partial<T> | null {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as Partial<T>) : null;
  } catch {
    return null;
  }
}

function write(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value));
  } catch {
    // Sin almacenamiento solo se pierde la memoria entre sesiones.
  }
}

export function loadPrefs(): Preferences {
  const saved = read<Omit<Preferences, "viewMode"> & { viewMode: string }>(PREFS_KEY) ?? {};
  // «icons» era el nombre de Iconos medianos en la primera versión.
  const rawView = saved.viewMode === "icons" ? "medium" : saved.viewMode;
  const viewMode = (VIEW_MODES as readonly string[]).includes(rawView ?? "") ? (rawView as ViewMode) : DEFAULT_PREFS.viewMode;
  const rawSize = Number(saved.iconSize);
  const iconSize =
    Number.isFinite(rawSize) && rawSize >= MIN_ICON && rawSize <= MAX_ICON
      ? rawSize
      : viewMode === "details"
        ? DEFAULT_PREFS.iconSize
        : ICON_SIZES[viewMode];
  return { ...DEFAULT_PREFS, ...saved, viewMode, iconSize };
}

export function savePrefs(prefs: Preferences) {
  write(PREFS_KEY, prefs);
}

export function loadTabs(): SavedTabs | null {
  const saved = read<SavedTabs>(TABS_KEY);
  if (!saved || !Array.isArray(saved.locations) || saved.locations.length === 0) return null;
  const locations = saved.locations.filter((l): l is string => typeof l === "string");
  if (locations.length === 0) return null;
  const activeIndex = Math.min(Math.max(saved.activeIndex ?? 0, 0), locations.length - 1);
  return { locations, activeIndex };
}

export function saveTabs(tabs: SavedTabs) {
  write(TABS_KEY, tabs);
}
