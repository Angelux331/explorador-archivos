import { Dismiss20Regular } from "@fluentui/react-icons";
import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import {
  getAppearance,
  getSystemAccent,
  normalizeHex,
  onAppearanceChange,
  parseHex,
  refreshSystemAccent,
  setAppearance,
  SWATCHES,
  type AccentMode,
  type Appearance,
  type ThemeMode,
} from "../lib/appearance";
import { api, runtimeAvailable } from "../lib/api";

interface Props {
  onClose: () => void;
}

const MODES: { value: ThemeMode; label: string }[] = [
  { value: "system", label: "Sistema" },
  { value: "light", label: "Claro" },
  { value: "dark", label: "Oscuro" },
];

/** Opciones de apariencia: modo y color de la luz (Boreal, el del sistema o uno propio). */
export function OptionsDialog({ onClose }: Props) {
  // "windows", "linux" u otro: da nombre a la opción «del sistema».
  const [os, setOs] = useState<string | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const previousFocus = useRef<Element | null>(null);
  const [appearance, setLocal] = useState<Appearance>(getAppearance());
  const [systemAccent, setSystemAccent] = useState<string | null>(getSystemAccent());
  const [hex, setHex] = useState(appearance.custom);
  const [hexError, setHexError] = useState(false);

  const systemName = os === "windows" ? "Windows" : os === "linux" ? "Linux" : null;
  const accents: { value: AccentMode; label: string }[] = [
    { value: "boreal", label: "Boreal" },
    { value: "system", label: systemName ? `De ${systemName}` : "Del sistema" },
    { value: "custom", label: "Personalizado" },
  ];

  useEffect(() => {
    previousFocus.current = document.activeElement;
    ref.current?.querySelector<HTMLButtonElement>("[aria-checked='true']")?.focus();
    void refreshSystemAccent().then(setSystemAccent);
    if (runtimeAvailable) void api.platformInfo().then((p) => setOs(p.os)).catch(() => {});
    const off = onAppearanceChange(() => {
      setLocal(getAppearance());
      setSystemAccent(getSystemAccent());
    });
    return () => {
      off();
      (previousFocus.current as HTMLElement | null)?.focus?.();
    };
  }, []);

  const update = (patch: Partial<Appearance>) => {
    const next = { ...getAppearance(), ...patch };
    setAppearance(next);
    setLocal(next);
  };

  const commitHex = (value: string) => {
    if (parseHex(value)) {
      const clean = normalizeHex(value);
      setHex(clean);
      setHexError(false);
      update({ accent: "custom", custom: clean });
    } else if (value.trim()) setHexError(true);
  };

  // El foco no sale del diálogo; las flechas recorren cada grupo de opciones.
  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
      return;
    }
    if (e.key !== "Tab") return;
    const items = Array.from(ref.current?.querySelectorAll<HTMLElement>("button, input") ?? []);
    if (items.length === 0) return;
    const index = items.indexOf(document.activeElement as HTMLElement);
    const next = e.shiftKey ? (index <= 0 ? items.length - 1 : index - 1) : (index + 1) % items.length;
    items[next].focus();
    e.preventDefault();
  };

  const systemNote = !runtimeAvailable
    ? "Solo está disponible en la app de escritorio."
    : systemAccent
      ? systemName === "Linux"
        ? "Usa el color de acento del escritorio (GNOME o KDE) y lo sigue cuando lo cambias allí."
        : "Usa el color de énfasis de Windows (Configuración → Personalización → Colores) y lo sigue cuando lo cambias allí."
      : "No se pudo leer el color del sistema: se usa Boreal.";

  return (
    <div className="dialog-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={ref} className="dialog options" role="dialog" aria-modal="true" aria-labelledby="options-title" onKeyDown={onKeyDown}>
        <div className="options-head">
          <h2 id="options-title" className="dialog-title">
            Opciones
          </h2>
          <button type="button" className="options-close" aria-label="Cerrar" title="Cerrar (Esc)" onClick={onClose}>
            <Dismiss20Regular />
          </button>
        </div>

        <div className="options-body">
          <h3 className="options-section">Apariencia</h3>

          <div className="options-row">
            <div className="options-label">
              <span>Modo</span>
              <small>Sistema sigue el tema claro u oscuro de {systemName ?? "tu sistema"}.</small>
            </div>
            <Segmented label="Modo" items={MODES} value={appearance.mode} onChange={(mode) => update({ mode })} />
          </div>

          <div className="options-row">
            <div className="options-label">
              <span>Color</span>
              <small>La luz: selección, pestaña activa, progreso y botones principales.</small>
            </div>
            <Segmented label="Color" items={accents} value={appearance.accent} onChange={(accent) => update({ accent })} />
          </div>

          {appearance.accent === "system" && (
            <div className="options-detail">
              <span className="swatch swatch--sample" style={{ background: systemAccent ?? "transparent" }} aria-hidden />
              <span className="options-note">{systemNote}</span>
            </div>
          )}

          {appearance.accent === "custom" && (
            <div className="options-detail options-detail--custom">
              <div className="swatches" role="radiogroup" aria-label="Colores">
                {SWATCHES.map((color) => (
                  <button
                    key={color}
                    type="button"
                    role="radio"
                    aria-checked={appearance.custom === color}
                    aria-label={color}
                    title={color}
                    className="swatch"
                    style={{ background: color }}
                    onClick={() => {
                      setHex(color);
                      setHexError(false);
                      update({ accent: "custom", custom: color });
                    }}
                  />
                ))}
              </div>
              <label className="options-hex">
                <span>Código</span>
                <input
                  className="options-input"
                  value={hex}
                  maxLength={7}
                  spellCheck={false}
                  aria-invalid={hexError}
                  onChange={(e) => {
                    setHex(e.target.value);
                    setHexError(false);
                  }}
                  onBlur={(e) => commitHex(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitHex((e.target as HTMLInputElement).value);
                  }}
                />
                <input
                  type="color"
                  className="options-picker"
                  aria-label="Elegir cualquier color"
                  title="Elegir cualquier color"
                  value={parseHex(hex) ? normalizeHex(hex) : appearance.custom}
                  onChange={(e) => commitHex(e.target.value)}
                />
              </label>
              {hexError && <p className="options-error">Escribe un color como #38C8FF.</p>}
            </div>
          )}
        </div>

        <div className="dialog-actions">
          <button type="button" className="button button--primary" onClick={onClose}>
            Listo
          </button>
        </div>
      </div>
    </div>
  );
}

function Segmented<T extends string>({
  label,
  items,
  value,
  onChange,
}: {
  label: string;
  items: { value: T; label: string }[];
  value: T;
  onChange: (value: T) => void;
}) {
  const move = (e: KeyboardEvent<HTMLDivElement>) => {
    const dir = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!dir) return;
    e.preventDefault();
    const group = e.currentTarget;
    const i = items.findIndex((it) => it.value === value);
    const next = items[(i + dir + items.length) % items.length];
    onChange(next.value);
    requestAnimationFrame(() => group.querySelector<HTMLButtonElement>(`[data-value='${next.value}']`)?.focus());
  };
  return (
    <div className="segmented" role="radiogroup" aria-label={label} onKeyDown={move}>
      {items.map((it) => (
        <button
          key={it.value}
          type="button"
          role="radio"
          data-value={it.value}
          aria-checked={it.value === value}
          tabIndex={it.value === value ? 0 : -1}
          className="segmented-item"
          onClick={() => onChange(it.value)}
        >
          {it.label}
        </button>
      ))}
    </div>
  );
}
