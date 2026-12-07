import { useEffect, useRef, useState, type KeyboardEvent } from "react";

export type ArchiveFormat = "rar" | "zip";

interface AddToArchiveDialogProps {
  defaultName: string;
  /** ¿Se pueden crear RAR? (hace falta el programa rar de RARLAB / WinRAR). */
  canRar: boolean;
  onAccept: (name: string, format: ArchiveFormat) => void;
  onClose: () => void;
}

/** «Añadir al archivo…», como el diálogo de WinRAR: nombre y formato del comprimido. */
export function AddToArchiveDialog({ defaultName, canRar, onAccept, onClose }: AddToArchiveDialogProps) {
  const ref = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const [name, setName] = useState(defaultName);
  const [format, setFormat] = useState<ArchiveFormat>(canRar ? "rar" : "zip");

  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    inputRef.current?.select();
    return () => previous?.focus?.();
  }, []);

  const accept = () => {
    const clean = name.trim();
    if (clean) onAccept(clean, format);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "Enter") {
      e.preventDefault();
      accept();
    }
  };

  return (
    <div className="dialog-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={ref} className="dialog add-archive" role="dialog" aria-modal="true" aria-labelledby="add-archive-title" onKeyDown={onKeyDown}>
        <div className="dialog-body add-archive-body">
          <h2 id="add-archive-title" className="dialog-title">
            Nombre y parámetros del archivo
          </h2>
          <label className="add-archive-field">
            <span>Nombre del archivo</span>
            <span className="add-archive-name">
              <input ref={inputRef} className="rename-input" value={name} spellCheck={false} onChange={(e) => setName(e.target.value)} />
              <span className="add-archive-ext">.{format}</span>
            </span>
          </label>
          <fieldset className="add-archive-formats">
            <legend>Formato del archivo</legend>
            <label title={canRar ? undefined : "Instala el programa rar (RARLAB) para crear archivos RAR."}>
              <input type="radio" name="formato" checked={format === "rar"} disabled={!canRar} onChange={() => setFormat("rar")} />
              RAR{canRar ? "" : " (requiere el programa rar)"}
            </label>
            <label>
              <input type="radio" name="formato" checked={format === "zip"} onChange={() => setFormat("zip")} />
              ZIP
            </label>
          </fieldset>
        </div>
        <div className="dialog-actions">
          <button type="button" className="button button--primary" disabled={!name.trim()} onClick={accept}>
            Aceptar
          </button>
          <button type="button" className="button" onClick={onClose}>
            Cancelar
          </button>
        </div>
      </div>
    </div>
  );
}
