import { useLayoutEffect, useRef, type MouseEvent as ReactMouseEvent, type RefObject } from "react";
import { combineMarquee, marqueeHits, rectFromPoints, type Box } from "../lib/marquee";
import type { Selection } from "../lib/selection";

const START_DISTANCE = 4;
const SCROLL_EDGE = 28;
/** Igual que la transición de salida de `.marquee` en CSS. */
const LEAVE_MS = 140;

/**
 * Selección arrastrando un rectángulo desde una zona vacía de la lista.
 *
 * El rectángulo se mueve tocando el DOM directamente en cada fotograma: pasar
 * su posición por el estado de React volvería a pintar toda la lista sesenta
 * veces por segundo y se notaría a tirones. React solo se entera cuando cambia
 * lo que queda seleccionado.
 */
export function useMarquee(
  listRef: RefObject<HTMLDivElement | null>,
  selection: Selection,
  onSelection: (selection: Selection) => void,
) {
  const boxRef = useRef<HTMLDivElement>(null);
  const latest = useRef({ selection, onSelection });
  useLayoutEffect(() => {
    latest.current = { selection, onSelection };
  });

  /** Devuelve false si el clic no debe iniciar un rectángulo (p. ej. en la barra de desplazamiento). */
  const begin = (e: ReactMouseEvent): boolean => {
    const list = listRef.current;
    if (!list) return false;
    const bounds = list.getBoundingClientRect();
    if (e.clientX >= bounds.left + list.clientWidth || e.clientY >= bounds.top + list.clientHeight) return false;

    const toContent = (x: number, y: number) => {
      const b = list.getBoundingClientRect();
      return { x: x - b.left + list.scrollLeft, y: y - b.top + list.scrollTop };
    };
    const origin = toContent(e.clientX, e.clientY);
    const toggle = e.ctrlKey || e.metaKey;
    const base = toggle ? new Set(latest.current.selection.selected) : new Set<string>();
    const boxes: Box[] = Array.from(list.querySelectorAll<HTMLElement>("[data-path]")).map((el) => ({
      path: el.dataset.path ?? "",
      left: el.offsetLeft,
      top: el.offsetTop,
      width: el.offsetWidth,
      height: el.offsetHeight,
    }));

    const box = boxRef.current;
    let pointer = { x: e.clientX, y: e.clientY };
    let active = false;
    let lastFrame = "";
    let lastHits = "";
    let frame = 0;

    const update = () => {
      // Nada que hacer si ni el puntero ni el desplazamiento han cambiado.
      const frameKey = `${pointer.x},${pointer.y},${list.scrollLeft},${list.scrollTop}`;
      if (frameKey === lastFrame) return;
      lastFrame = frameKey;

      const current = toContent(pointer.x, pointer.y);
      if (!active && Math.hypot(current.x - origin.x, current.y - origin.y) < START_DISTANCE) return;
      active = true;
      const area = rectFromPoints(origin, {
        x: Math.max(0, Math.min(current.x, list.scrollWidth)),
        y: Math.max(0, Math.min(current.y, list.scrollHeight)),
      });
      if (box) {
        box.hidden = false;
        box.classList.remove("is-leaving");
        box.style.transform = `translate(${area.left}px, ${area.top}px)`;
        box.style.width = `${area.width}px`;
        box.style.height = `${area.height}px`;
      }

      const hits = marqueeHits(boxes, area);
      const signature = hits.join("\u0000");
      if (signature === lastHits) return;
      lastHits = signature;
      latest.current.onSelection({
        selected: combineMarquee(base, hits, toggle),
        anchor: hits[0] ?? null,
        focus: hits[hits.length - 1] ?? null,
      });
    };

    // Un único bucle por fotograma: aplica el movimiento y desplaza la lista
    // si el puntero está cerca del borde superior o inferior.
    const loop = () => {
      const b = list.getBoundingClientRect();
      let dy = 0;
      if (pointer.y < b.top + SCROLL_EDGE) dy = -Math.ceil((b.top + SCROLL_EDGE - pointer.y) / 3);
      else if (pointer.y > b.bottom - SCROLL_EDGE) dy = Math.ceil((pointer.y - (b.bottom - SCROLL_EDGE)) / 3);
      if (active && dy !== 0) list.scrollTop += dy;
      update();
      frame = requestAnimationFrame(loop);
    };

    const onMove = (ev: MouseEvent) => {
      pointer = { x: ev.clientX, y: ev.clientY };
    };
    const onUp = () => {
      cancelAnimationFrame(frame);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      if (!box || !active) return;
      // Sale con un fundido corto en lugar de desaparecer de golpe.
      box.classList.add("is-leaving");
      window.setTimeout(() => {
        if (box.classList.contains("is-leaving")) box.hidden = true;
      }, LEAVE_MS);
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    frame = requestAnimationFrame(loop);
    return true;
  };

  return { begin, boxRef };
}
