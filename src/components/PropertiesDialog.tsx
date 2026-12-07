import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { api, errorMessage } from "../lib/api";
import { typeInfo } from "../lib/fileTypes";
import { formatBytes, formatDate, pluralize } from "../lib/format";
import { displayPath, isArchiveLocation } from "../lib/locations";
import type { Entry, Properties } from "../lib/types";
import { FileIcon } from "./FileIcon";

const exact = new Intl.NumberFormat("es-ES");

/** Ventana de Propiedades de uno o varios elementos, con los datos reales del disco. */
export function PropertiesDialog({
  items,
  native = false,
  onClose,
}: {
  items: Entry[];
  /** Windows: ofrecer también su propia ventana de Propiedades. */
  native?: boolean;
  onClose: () => void;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [props, setProps] = useState<Properties | null>(null);
  const [error, setError] = useState<string | null>(null);
  const single = items.length === 1 ? items[0] : null;
  const offerNative = native && !items.some((e) => isArchiveLocation(e.path));

  const openNative = () => {
    api.nativeProperties(items.map((e) => e.path)).then(onClose, (e) => setError(errorMessage(e)));
  };

  useEffect(() => {
    let cancelled = false;
    api.itemProperties(items.map((e) => e.path)).then(
      (result) => !cancelled && setProps(result),
      (e) => !cancelled && setError(errorMessage(e)),
    );
    return () => {
      cancelled = true;
    };
  }, [items]);

  useEffect(() => {
    const previous = document.activeElement as HTMLElement | null;
    ref.current?.querySelector<HTMLButtonElement>(".button--primary")?.focus();
    return () => previous?.focus?.();
  }, []);

  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape" || (e.key === "Enter" && !(e.target as HTMLElement).closest(".properties-native"))) {
      e.preventDefault();
      onClose();
    } else if (e.key === "Tab") {
      // El foco no sale del diálogo: va y viene entre sus botones.
      e.preventDefault();
      const buttons = [...(ref.current?.querySelectorAll<HTMLButtonElement>(".dialog-actions button") ?? [])];
      const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
      buttons[(at + (e.shiftKey ? buttons.length - 1 : 1)) % buttons.length]?.focus();
    }
  };

  const title = single ? `Propiedades de «${single.name}»` : `Propiedades de ${pluralize(items.length, "elemento", "elementos")}`;
  const type = single
    ? typeInfo(single).description
    : items.every((e) => e.isDir)
      ? "Carpetas"
      : new Set(items.map((e) => typeInfo(e).description)).size === 1
        ? `Todos de tipo ${typeInfo(items[0]).description}`
        : "Varios tipos";

  const sizeText = (bytes: number) => `${formatBytes(bytes)} (${exact.format(bytes)} bytes)`;
  const rows: [string, ReactNode][] = [];
  rows.push(["Tipo", type]);
  if (props?.location) rows.push(["Ubicación", displayPath(props.location)]);
  if (!props && !error) rows.push(["Tamaño", "Calculando…"]);
  if (props) {
    rows.push(["Tamaño", props.complete ? sizeText(props.totalBytes) : `Al menos ${sizeText(props.totalBytes)}`]);
    const showsContents = !single || single.isDir;
    if (showsContents) {
      rows.push([
        "Contiene",
        `${pluralize(props.files, "archivo", "archivos")}, ${pluralize(props.folders, "carpeta", "carpetas")}${props.complete ? "" : " (recuento detenido por tardar demasiado)"}`,
      ]);
    }
    const details = props.single;
    if (details) {
      if (details.isSymlink && details.linkTarget) rows.push(["Destino del enlace", details.linkTarget]);
      if (details.created !== null) rows.push(["Creado", formatDate(details.created)]);
      if (details.modified !== null) rows.push(["Modificado", formatDate(details.modified)]);
      if (details.accessed !== null) rows.push(["Último acceso", formatDate(details.accessed)]);
      const attributes = [details.readonly && "Solo lectura", details.hidden && "Oculto", details.inArchive && "Dentro de un archivo comprimido"]
        .filter(Boolean)
        .join(" · ");
      rows.push(["Atributos", attributes || "Ninguno"]);
      if (details.permissions) rows.push(["Permisos", details.permissions]);
      if (details.owner) rows.push(["Propietario", details.group ? `${details.owner} (grupo ${details.group})` : details.owner]);
    }
  }

  return (
    <div className="dialog-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div ref={ref} className="dialog properties" role="dialog" aria-modal="true" aria-labelledby="properties-title" onKeyDown={onKeyDown}>
        <div className="properties-head">
          {single ? (
            <FileIcon isDir={single.isDir} extension={single.extension} isSymlink={single.isSymlink} size={40} />
          ) : (
            <FileIcon isDir={false} extension={null} size={40} />
          )}
          <h2 id="properties-title" className="dialog-title properties-title">
            {title}
          </h2>
        </div>
        <dl className="properties-list">
          {rows.map(([label, value]) => (
            <div key={label} className="properties-row">
              <dt>{label}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
        {error && (
          <p className="properties-error" role="alert">
            {error}
          </p>
        )}
        <div className="dialog-actions">
          {offerNative && (
            <button type="button" className="button properties-native" onClick={openNative}>
              Propiedades de Windows…
            </button>
          )}
          <button type="button" className="button button--primary" onClick={onClose}>
            Cerrar
          </button>
        </div>
      </div>
    </div>
  );
}
