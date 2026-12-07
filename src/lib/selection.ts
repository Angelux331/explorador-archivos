// Reglas de selección del Explorador: clic, Ctrl+clic, Mayús+clic y teclado.
// Funciones puras sobre la lista visible (en orden) de rutas.

export interface Selection {
  selected: ReadonlySet<string>;
  /** Punto fijo de los rangos con Mayús. */
  anchor: string | null;
  /** Elemento con el foco de teclado. */
  focus: string | null;
}

export interface Modifiers {
  ctrl: boolean;
  shift: boolean;
}

export const EMPTY_SELECTION: Selection = { selected: new Set(), anchor: null, focus: null };

function range(paths: readonly string[], from: string, to: string): string[] {
  const a = paths.indexOf(from);
  const b = paths.indexOf(to);
  if (a === -1 || b === -1) return [to];
  return paths.slice(Math.min(a, b), Math.max(a, b) + 1);
}

export function clickSelect(sel: Selection, paths: readonly string[], path: string, mods: Modifiers): Selection {
  if (mods.shift && sel.anchor && paths.includes(sel.anchor)) {
    const span = range(paths, sel.anchor, path);
    const selected = mods.ctrl ? new Set([...sel.selected, ...span]) : new Set(span);
    return { selected, anchor: sel.anchor, focus: path };
  }
  if (mods.ctrl) {
    const selected = new Set(sel.selected);
    if (selected.has(path)) selected.delete(path);
    else selected.add(path);
    return { selected, anchor: path, focus: path };
  }
  return { selected: new Set([path]), anchor: path, focus: path };
}

/** Mueve el foco a `index` (flechas, Inicio, Fin…). */
export function focusIndex(sel: Selection, paths: readonly string[], index: number, mods: Modifiers): Selection {
  if (paths.length === 0) return sel;
  const path = paths[Math.max(0, Math.min(index, paths.length - 1))];
  if (mods.shift) {
    const anchor = sel.anchor && paths.includes(sel.anchor) ? sel.anchor : path;
    return { selected: new Set(range(paths, anchor, path)), anchor, focus: path };
  }
  // Ctrl+flecha mueve el foco sin cambiar la selección; Ctrl+Espacio la alterna.
  if (mods.ctrl) return { ...sel, focus: path };
  return { selected: new Set([path]), anchor: path, focus: path };
}

export function toggleFocused(sel: Selection): Selection {
  if (!sel.focus) return sel;
  return clickSelect(sel, [sel.focus], sel.focus, { ctrl: true, shift: false });
}

export function selectAll(sel: Selection, paths: readonly string[]): Selection {
  return { ...sel, selected: new Set(paths) };
}

export function invertSelection(sel: Selection, paths: readonly string[]): Selection {
  return { ...sel, selected: new Set(paths.filter((p) => !sel.selected.has(p))) };
}

/**
 * Tras recargar, conserva la selección de los elementos que siguen existiendo.
 * Devuelve el mismo objeto si no cambia nada, para no provocar renders.
 */
export function pruneSelection(sel: Selection, paths: readonly string[]): Selection {
  const present = new Set(paths);
  const stale =
    [...sel.selected].some((p) => !present.has(p)) ||
    (sel.anchor !== null && !present.has(sel.anchor)) ||
    (sel.focus !== null && !present.has(sel.focus));
  if (!stale) return sel;
  return {
    selected: new Set([...sel.selected].filter((p) => present.has(p))),
    anchor: sel.anchor !== null && present.has(sel.anchor) ? sel.anchor : null,
    focus: sel.focus !== null && present.has(sel.focus) ? sel.focus : null,
  };
}
