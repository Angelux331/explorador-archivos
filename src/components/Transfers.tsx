import { Dismiss16Regular } from "@fluentui/react-icons";
import { createPortal } from "react-dom";
import { formatBytes, pluralize } from "../lib/format";
import { baseName } from "../lib/locations";
import { describeCount, useFileOps, type TransferView } from "../state/fileOps";
import { useToastSlot } from "./Toasts";

/** Progreso de copias y movimientos, encima de los avisos. */
export function Transfers() {
  const slot = useToastSlot();
  const { transfers, cancelTransfer, dismissTransfer } = useFileOps();
  if (!slot || transfers.length === 0) return null;
  return createPortal(
    transfers.map((t) => (
      <TransferCard key={t.jobId} view={t} onCancel={() => cancelTransfer(t.jobId)} onDismiss={() => dismissTransfer(t.jobId)} />
    )),
    slot,
  );
}

function TransferCard({ view, onCancel, onDismiss }: { view: TransferView; onCancel: () => void; onDismiss: () => void }) {
  const { progress, outcome } = view;
  const verb = { move: "Moviendo", extract: "Extrayendo", compress: "Comprimiendo", copy: "Copiando" }[view.mode ?? "copy"];
  const target = view.destination ? ` a «${baseName(view.destination)}»` : "";
  const count = view.count ?? progress?.totalItems;
  const title = `${verb} ${count ? describeCount(count) : "elementos"}${target}`;

  let status: string;
  let ratio: number | null = null;
  if (outcome?.error) status = outcome.error.message;
  else if (outcome?.cancelled) status = "Operación cancelada.";
  else if (outcome) {
    status = outcome.skipped > 0 ? `Completado. ${pluralize(outcome.skipped, "elemento omitido", "elementos omitidos")}.` : "Completado.";
    ratio = 1;
  } else if (!progress?.counted) status = "Calculando…";
  else {
    ratio = progress.totalBytes > 0 ? progress.doneBytes / progress.totalBytes : progress.doneItems / Math.max(progress.totalItems, 1);
    status = `${progress.doneItems} de ${describeCount(progress.totalItems)}`;
    if (progress.totalBytes > 0) status += ` · ${formatBytes(progress.doneBytes)} de ${formatBytes(progress.totalBytes)}`;
  }

  const running = !outcome;
  const tone = outcome?.error ? " transfer--error" : outcome ? " transfer--done" : "";

  return (
    <div className={`toast transfer${tone}`} role={outcome?.error ? "alert" : "status"} aria-label={title}>
      <div className="transfer-body">
        <div className="transfer-title">{title}</div>
        <div
          className={`transfer-bar${ratio === null && running ? " is-indeterminate" : ""}`}
          role="progressbar"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={ratio === null ? undefined : Math.round(ratio * 100)}
        >
          <span style={ratio === null ? undefined : { width: `${Math.round(ratio * 100)}%` }} />
        </div>
        <div className="transfer-status">{status}</div>
        {running && progress?.current && <div className="transfer-current">{progress.current}</div>}
      </div>
      {running ? (
        <button type="button" className="button transfer-cancel" onClick={onCancel}>
          Cancelar
        </button>
      ) : (
        <button type="button" className="icon-button toast-close" aria-label="Cerrar" onClick={onDismiss}>
          <Dismiss16Regular />
        </button>
      )}
    </div>
  );
}
