import { describe, expect, it } from "vitest";
import {
  clickSelect,
  EMPTY_SELECTION,
  focusIndex,
  invertSelection,
  pruneSelection,
  selectAll,
  toggleFocused,
} from "./selection";

const paths = ["a", "b", "c", "d", "e"];
const none = { ctrl: false, shift: false };
const ctrl = { ctrl: true, shift: false };
const shift = { ctrl: false, shift: true };
const list = (s: { selected: ReadonlySet<string> }) => [...s.selected].sort();

describe("selección con ratón", () => {
  it("clic simple reemplaza la selección", () => {
    let s = clickSelect(EMPTY_SELECTION, paths, "b", none);
    s = clickSelect(s, paths, "d", none);
    expect(list(s)).toEqual(["d"]);
  });

  it("Ctrl+clic alterna elementos sueltos", () => {
    let s = clickSelect(EMPTY_SELECTION, paths, "a", none);
    s = clickSelect(s, paths, "c", ctrl);
    expect(list(s)).toEqual(["a", "c"]);
    s = clickSelect(s, paths, "a", ctrl);
    expect(list(s)).toEqual(["c"]);
  });

  it("Mayús+clic selecciona el rango desde el ancla, en ambos sentidos", () => {
    let s = clickSelect(EMPTY_SELECTION, paths, "c", none);
    s = clickSelect(s, paths, "e", shift);
    expect(list(s)).toEqual(["c", "d", "e"]);
    s = clickSelect(s, paths, "a", shift);
    expect(list(s)).toEqual(["a", "b", "c"]);
  });

  it("Ctrl+Mayús+clic añade el rango a lo ya seleccionado", () => {
    let s = clickSelect(EMPTY_SELECTION, paths, "a", none);
    s = clickSelect(s, paths, "d", ctrl);
    s = clickSelect(s, paths, "e", { ctrl: true, shift: true });
    expect(list(s)).toEqual(["a", "d", "e"]);
  });
});

describe("selección con teclado", () => {
  it("las flechas seleccionan y Mayús extiende", () => {
    let s = focusIndex(EMPTY_SELECTION, paths, 1, none);
    s = focusIndex(s, paths, 3, shift);
    expect(list(s)).toEqual(["b", "c", "d"]);
    expect(s.focus).toBe("d");
  });

  it("Ctrl mueve el foco sin seleccionar y Ctrl+Espacio alterna", () => {
    let s = focusIndex(EMPTY_SELECTION, paths, 0, none);
    s = focusIndex(s, paths, 2, ctrl);
    expect(list(s)).toEqual(["a"]);
    s = toggleFocused(s);
    expect(list(s)).toEqual(["a", "c"]);
  });

  it("los índices fuera de rango se ajustan a los extremos", () => {
    expect(focusIndex(EMPTY_SELECTION, paths, 99, none).focus).toBe("e");
    expect(focusIndex(EMPTY_SELECTION, paths, -5, none).focus).toBe("a");
  });
});

describe("operaciones de conjunto", () => {
  it("seleccionar todo e invertir", () => {
    let s = clickSelect(EMPTY_SELECTION, paths, "b", none);
    expect(list(selectAll(s, paths))).toEqual(paths);
    s = invertSelection(s, paths);
    expect(list(s)).toEqual(["a", "c", "d", "e"]);
  });

  it("al recargar se conserva lo que sigue existiendo", () => {
    let s = clickSelect(EMPTY_SELECTION, paths, "b", none);
    s = clickSelect(s, paths, "d", ctrl);
    const pruned = pruneSelection(s, ["a", "b", "c"]);
    expect(list(pruned)).toEqual(["b"]);
    expect(pruned.focus).toBeNull();
  });

  it("si nada cambia devuelve el mismo objeto", () => {
    const s = clickSelect(EMPTY_SELECTION, paths, "b", none);
    expect(pruneSelection(s, paths)).toBe(s);
  });
});
