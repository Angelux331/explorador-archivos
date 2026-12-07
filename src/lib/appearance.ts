import { api, runtimeAvailable } from "./api";

/**
 * Apariencia: modo (sistema, claro, oscuro) y color de la luz (Boreal, el del
 * sistema —Windows o el escritorio de Linux— o uno personalizado). El modo se
 * escribe como data-theme en <html>; el color sobrescribe los tokens --signal,
 * --accent… de styles.css con variantes que mantienen el contraste en cada tema.
 */

export type ThemeMode = "system" | "light" | "dark";
export type AccentMode = "boreal" | "system" | "custom";

export interface Appearance {
  mode: ThemeMode;
  accent: AccentMode;
  /** #rrggbb usado cuando accent es "custom". */
  custom: string;
}

export const DEFAULT_APPEARANCE: Appearance = { mode: "system", accent: "boreal", custom: "#38c8ff" };

export const SWATCHES = ["#3df5b0", "#38c8ff", "#4f8cff", "#7c5cff", "#c084fc", "#ff5c8a", "#ff7a45", "#f5b82e", "#a3e635", "#2dd4bf"];

const KEY = "explorador.apariencia";
const root = document.documentElement;
const darkQuery = window.matchMedia("(prefers-color-scheme: dark)");

let current: Appearance = DEFAULT_APPEARANCE;
let systemAccent: string | null = null;
const listeners = new Set<() => void>();

export function loadAppearance(): Appearance {
  try {
    const raw = localStorage.getItem(KEY);
    if (!raw) return DEFAULT_APPEARANCE;
    const saved = JSON.parse(raw) as Partial<Appearance>;
    return {
      mode: saved.mode === "light" || saved.mode === "dark" ? saved.mode : "system",
      accent: saved.accent === "system" || saved.accent === "custom" ? saved.accent : "boreal",
      custom: parseHex(saved.custom ?? "") ? normalizeHex(saved.custom!) : DEFAULT_APPEARANCE.custom,
    };
  } catch {
    return DEFAULT_APPEARANCE;
  }
}

export function getAppearance(): Appearance {
  return current;
}

export function getSystemAccent(): string | null {
  return systemAccent;
}

export function onAppearanceChange(handler: () => void): () => void {
  listeners.add(handler);
  return () => listeners.delete(handler);
}

export function setAppearance(next: Appearance) {
  current = next;
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    // Sin almacenamiento solo se pierde la preferencia entre sesiones.
  }
  apply();
}

/** Lee de nuevo el color del sistema (al abrir Opciones o al volver a la ventana). */
export async function refreshSystemAccent(): Promise<string | null> {
  if (!runtimeAvailable) return null;
  try {
    const value = await api.systemAccent();
    const next = value && parseHex(value) ? normalizeHex(value) : null;
    if (next !== systemAccent) {
      systemAccent = next;
      if (current.accent === "system") apply();
      else listeners.forEach((l) => l());
    }
  } catch {
    // Sin color del sistema se usa Boreal.
  }
  return systemAccent;
}

/** Aplica la apariencia guardada antes del primer pintado y sigue los cambios del sistema. */
export function initAppearance() {
  current = loadAppearance();
  apply();
  darkQuery.addEventListener("change", () => {
    if (current.mode === "system") apply();
  });
  void refreshSystemAccent();
  window.addEventListener("focus", () => {
    if (current.accent === "system") void refreshSystemAccent();
  });
}

const ACCENT_PROPS = ["--signal", "--signal-strong", "--next", "--accent", "--accent-fill", "--accent-on"];

function apply() {
  const dark = current.mode === "dark" || (current.mode === "system" && darkQuery.matches);
  root.dataset.theme = dark ? "dark" : "light";
  for (const p of ACCENT_PROPS) root.style.removeProperty(p);
  const base = current.accent === "custom" ? parseHex(current.custom) : current.accent === "system" ? parseHex(systemAccent ?? "") : null;
  if (base) {
    for (const [prop, value] of Object.entries(derive(base, dark))) root.style.setProperty(prop, value);
  }
  listeners.forEach((l) => l());
}

// ---------------------------------------------------------------- colores

type Rgb = [number, number, number];

export function parseHex(hex: string): Rgb | null {
  let s = hex.trim().replace(/^#/, "");
  if (s.length === 3) s = s.split("").map((c) => c + c).join("");
  if (!/^[0-9a-f]{6}$/i.test(s)) return null;
  const v = parseInt(s, 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

export function normalizeHex(hex: string): string {
  const rgb = parseHex(hex);
  return rgb ? toHex(rgb) : hex;
}

function toHex([r, g, b]: Rgb): string {
  return "#" + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
}

function toHsl([r, g, b]: Rgb): [number, number, number] {
  const R = r / 255, G = g / 255, B = b / 255;
  const max = Math.max(R, G, B), min = Math.min(R, G, B);
  const l = (max + min) / 2;
  if (max - min < 1e-9) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = max === R ? (G - B) / d + (G < B ? 6 : 0) : max === G ? (B - R) / d + 2 : (R - G) / d + 4;
  h *= 60;
  return [h, s, l];
}

function fromHsl(h: number, s: number, l: number): Rgb {
  h = (((h % 360) + 360) % 360) / 360;
  if (s < 1e-9) return [l * 255, l * 255, l * 255];
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  const hue = (t: number) => {
    if (t < 0) t += 1;
    if (t > 1) t -= 1;
    if (t < 1 / 6) return p + (q - p) * 6 * t;
    if (t < 1 / 2) return q;
    if (t < 2 / 3) return p + (q - p) * (2 / 3 - t) * 6;
    return p;
  };
  return [hue(h + 1 / 3) * 255, hue(h) * 255, hue(h - 1 / 3) * 255];
}

function luminance([r, g, b]: Rgb): number {
  const ch = (v: number) => {
    const x = v / 255;
    return x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * ch(r) + 0.7152 * ch(g) + 0.0722 * ch(b);
}

function contrast(a: Rgb, b: Rgb): number {
  const la = luminance(a), lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/**
 * El mismo reparto que en Respiro: la señal a una luminosidad que se lee sobre
 * el fondo, «siguiente» (foco) a un paso de tono, y en oscuro el botón
 * principal; en claro el botón principal sigue siendo tinta.
 */
export function derive(base: Rgb, dark: boolean): Record<string, string> {
  const [h, s0, l] = toHsl(base);
  const s = Math.max(s0, 0.45);
  const white: Rgb = [255, 255, 255];
  if (dark) {
    const signal = fromHsl(h, s, clamp(l, 0.58, 0.72));
    const on: Rgb = luminance(signal) > 0.35 ? [signal[0] * 0.12, signal[1] * 0.12, signal[2] * 0.12] : white;
    return {
      "--signal": toHex(signal),
      "--signal-strong": toHex(signal),
      "--next": toHex(fromHsl(h + 38, s, 0.62)),
      "--accent": toHex(signal),
      "--accent-fill": toHex(signal),
      "--accent-on": toHex(on),
    };
  }
  // En claro, una saturación muy alta a esa luminosidad da un color eléctrico: se modera.
  const sl = Math.min(s, 0.78);
  const signal = fromHsl(h, sl, clamp(l, 0.36, 0.48));
  let strong = signal;
  for (let i = 0; i < 20 && contrast(strong, white) < 4.5; i++) {
    const [sh, ss, sl] = toHsl(strong);
    strong = fromHsl(sh, ss, Math.max(0, sl - 0.04));
  }
  let next = fromHsl(h + 38, sl, 0.4);
  for (let i = 0; i < 20 && contrast(next, white) < 3; i++) {
    const [nh, ns, nl] = toHsl(next);
    next = fromHsl(nh, ns, Math.max(0, nl - 0.04));
  }
  return {
    "--signal": toHex(signal),
    "--signal-strong": toHex(strong),
    "--next": toHex(next),
    "--accent": toHex(strong),
  };
}
