import { describe, expect, it } from "vitest";
import { combineMarquee, marqueeHits, rectFromPoints, type Box } from "./marquee";

// Cuadrícula de 3 columnas de 100×100.
const boxes: Box[] = ["a", "b", "c", "d", "e", "f"].map((path, i) => ({
  path,
  left: (i % 3) * 100,
  top: Math.floor(i / 3) * 100,
  width: 100,
  height: 100,
}));

describe("selección por rectángulo", () => {
  it("normaliza el arrastre en cualquier dirección", () => {
    expect(rectFromPoints({ x: 150, y: 150 }, { x: 50, y: 20 })).toEqual({ left: 50, top: 20, width: 100, height: 130 });
  });

  it("selecciona lo que toca el rectángulo", () => {
    const rect = rectFromPoints({ x: 50, y: 50 }, { x: 150, y: 150 });
    expect(marqueeHits(boxes, rect)).toEqual(["a", "b", "d", "e"]);
  });

  it("rozar el borde exacto no cuenta", () => {
    const rect = rectFromPoints({ x: 100, y: 0 }, { x: 100, y: 50 });
    expect(marqueeHits(boxes, rect)).toEqual([]);
  });

  it("con Ctrl alterna sobre la selección previa", () => {
    const result = combineMarquee(new Set(["a", "f"]), ["a", "b"], true);
    expect([...result].sort()).toEqual(["b", "f"]);
  });

  it("sin Ctrl reemplaza la selección", () => {
    expect([...combineMarquee(new Set(["f"]), ["a"], false)]).toEqual(["a"]);
  });
});
