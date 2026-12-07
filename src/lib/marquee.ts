// Selección por rectángulo («marquee»): geometría pura, sin DOM.

export interface Box {
  path: string;
  left: number;
  top: number;
  width: number;
  height: number;
}

export interface Rect {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Rectángulo normalizado entre dos puntos, sea cual sea la dirección del arrastre. */
export function rectFromPoints(a: { x: number; y: number }, b: { x: number; y: number }): Rect {
  return {
    left: Math.min(a.x, b.x),
    top: Math.min(a.y, b.y),
    width: Math.abs(a.x - b.x),
    height: Math.abs(a.y - b.y),
  };
}

function intersects(box: Box, rect: Rect): boolean {
  return (
    box.left < rect.left + rect.width &&
    box.left + box.width > rect.left &&
    box.top < rect.top + rect.height &&
    box.top + box.height > rect.top
  );
}

/** Rutas cuyos elementos toca el rectángulo, en el orden de la lista. */
export function marqueeHits(boxes: readonly Box[], rect: Rect): string[] {
  return boxes.filter((b) => intersects(b, rect)).map((b) => b.path);
}

/**
 * Selección resultante. Sin Ctrl, solo lo que toca el rectángulo; con Ctrl,
 * el rectángulo alterna lo que ya estaba seleccionado, como en el Explorador.
 */
export function combineMarquee(base: ReadonlySet<string>, hits: readonly string[], toggle: boolean): Set<string> {
  if (!toggle) return new Set(hits);
  const result = new Set(base);
  for (const path of hits) {
    if (base.has(path)) result.delete(path);
    else result.add(path);
  }
  return result;
}
