import { isTauri } from "@tauri-apps/api/core";
import { currentMonitor, getCurrentWindow, PhysicalSize } from "@tauri-apps/api/window";
import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { initAppearance } from "./lib/appearance";
import "./styles.css";

// Lo que responde al teclado (flechas, Entrar, atajos) no se anima: con el
// ratón las transiciones suavizan; con el teclado estorbarían.
const root = document.documentElement;
const setInput = (mode: "keyboard" | "pointer") => {
  if (root.dataset.input !== mode) root.dataset.input = mode;
};
// Ctrl, Mayús o Alt solos (y su repetición al mantenerlos) acompañan al ratón
// —Ctrl+clic, Ctrl+rueda—: no cuentan como usar el teclado. Si contaran, al
// mantener Ctrl con la mano en el ratón el modo cambiaría sin parar.
const MODIFIERS = new Set(["Control", "Shift", "Alt", "AltGraph", "Meta", "OS", "CapsLock"]);
window.addEventListener("keydown", (e) => !MODIFIERS.has(e.key) && setInput("keyboard"), true);
window.addEventListener("pointerdown", () => setInput("pointer"), true);
window.addEventListener("pointermove", () => setInput("pointer"), { capture: true, passive: true });

// Tema (sistema, claro u oscuro) y color de la luz antes del primer pintado: sin destellos.
initAppearance();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);

// La ventana nace oculta (tauri.conf.json) y se muestra cuando la interfaz ya
// está pintada: una ventana transparente mostrada antes puede quedar a medio
// dibujar (sin los botones de la barra de título hasta redimensionarla).
async function revealWindow() {
  const win = getCurrentWindow();
  try {
    // Si el tamaño guardado no cabe en la pantalla actual, se ajusta a ella.
    const monitor = await currentMonitor();
    if (monitor && !(await win.isMaximized())) {
      const area = monitor.workArea?.size ?? monitor.size;
      const size = await win.outerSize();
      if (size.width > area.width || size.height > area.height) {
        await win.setSize(new PhysicalSize(Math.min(size.width, area.width), Math.min(size.height, area.height)));
      }
    }
  } catch {
    // Ajustar el tamaño es una mejora; mostrar la ventana es lo importante.
  }
  await win.show();
  await win.setFocus();
}

if (isTauri()) {
  let revealed = false;
  const reveal = () => {
    if (revealed) return;
    revealed = true;
    void revealWindow();
  };
  requestAnimationFrame(() => requestAnimationFrame(reveal));
  // WebKitGTK (Linux) no ejecuta requestAnimationFrame mientras la ventana está
  // oculta, y nace oculta: sin esto la ventana solo aparecía por el temporizador
  // de seguridad de 3 s del lado de Rust.
  if (/Linux/.test(navigator.userAgent) && document.visibilityState !== "visible") setTimeout(reveal, 60);
}
