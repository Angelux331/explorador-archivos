import { Grid20Regular, TextBulletListLtr20Regular } from "@fluentui/react-icons";
import { formatBytes, pluralize } from "../lib/format";
import type { ViewMode } from "../lib/prefs";

interface StatusBarProps {
  itemCount: number | null;
  selectionCount: number;
  /** null si la selección incluye carpetas (su tamaño requiere recorrerlas). */
  selectionBytes: number | null;
  /** Aviso secundario, p. ej. elementos que no se pudieron leer. */
  notice: string | null;
  viewMode: ViewMode;
  onViewMode: ((mode: ViewMode) => void) | null;
}

export function StatusBar({ itemCount, selectionCount, selectionBytes, notice, viewMode, onViewMode }: StatusBarProps) {
  return (
    <footer className="statusbar">
      <div className="statusbar-info" aria-live="polite">
        {itemCount !== null && <span>{pluralize(itemCount, "elemento", "elementos")}</span>}
        {selectionCount > 0 && (
          <span>
            {pluralize(selectionCount, "elemento seleccionado", "elementos seleccionados")}
            {selectionBytes !== null && ` ${formatBytes(selectionBytes)}`}
          </span>
        )}
        {notice && <span className="statusbar-notice">{notice}</span>}
      </div>
      {onViewMode && (
        <div className="statusbar-views" role="group" aria-label="Vista">
          <button
            type="button"
            className={`icon-button icon-button--small${viewMode === "details" ? " is-pressed" : ""}`}
            aria-pressed={viewMode === "details"}
            aria-label="Detalles"
            title="Muestra información sobre cada elemento de la ventana."
            onClick={() => onViewMode("details")}
          >
            <TextBulletListLtr20Regular />
          </button>
          <button
            type="button"
            className={`icon-button icon-button--small${viewMode === "large" ? " is-pressed" : ""}`}
            aria-pressed={viewMode === "large"}
            aria-label="Iconos grandes"
            title="Muestra los elementos con iconos grandes y miniaturas."
            onClick={() => onViewMode("large")}
          >
            <Grid20Regular />
          </button>
        </div>
      )}
    </footer>
  );
}
