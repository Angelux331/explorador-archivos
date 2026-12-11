import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { useDialog } from "../components/Dialog";
import { useNotify } from "../components/Toasts";
import { api, errorMessage, onTransferDone, onTransferProgress } from "../lib/api";
import { pluralize } from "../lib/format";
import { archiveRoot, isArchiveLocation, parseArchiveLocation } from "../lib/locations";
import type { CompressRequest, ConflictPolicy, TransferMode, TransferOutcome, TransferProgress } from "../lib/types";

export interface Clipboard {
  mode: "copy" | "cut";
  paths: string[];
}

export interface TransferView {
  jobId: number;
  mode?: TransferMode;
  destination?: string;
  count?: number;
  progress: TransferProgress | null;
  outcome: TransferOutcome | null;
}

interface FileOpsValue {
  /** Lo copiado o cortado en la app (compartido entre pestañas); sirve para atenuar lo cortado. */
  clipboard: Clipboard | null;
  /** Copiar o cortar: queda en la app y en el portapapeles del sistema. */
  setClipboard: (clipboard: Clipboard | null) => void;
  /** Hay algo que pegar: copiado aquí o archivos copiados en otra aplicación. */
  canPaste: boolean;
  /** Pega el portapapeles en `destination`, preguntando si hay conflictos. */
  paste: (destination: string) => Promise<void>;
  /** Copia o mueve `sources` a `destination` (al soltar un arrastre), preguntando si hay conflictos. */
  transfer: (sources: string[], destination: string, mode: "copy" | "move") => Promise<void>;
  /** «Extraer todo»: el comprimido entero a una carpeta nueva a su lado. */
  extractAll: (archive: string) => Promise<void>;
  /** «Extraer aquí»: el contenido va directamente a `destination`, preguntando si hay conflictos. */
  extractHere: (archive: string, destination: string) => Promise<void>;
  /** «Extraer ficheros…»: una carpeta nueva con el nombre del comprimido dentro de `folder`. */
  extractInto: (archive: string, folder: string) => Promise<void>;
  /** «Comprimir en»: crea un ZIP (o RAR/7z si hay programa) en segundo plano. */
  compress: (request: CompressRequest) => Promise<void>;
  transfers: TransferView[];
  cancelTransfer: (jobId: number) => void;
  dismissTransfer: (jobId: number) => void;
  /** Avisa cuando termina cualquier copia o movimiento. */
  onTransferFinished: (listener: (outcome: TransferOutcome) => void) => () => void;
}

const FileOpsContext = createContext<FileOpsValue | null>(null);

const DISMISS_AFTER_SUCCESS_MS = 1500;
const DISMISS_AFTER_CANCEL_MS = 3500;
/** Igual que el retardo de aparición de la tarjeta en CSS: lo más rápido no llega a verse. */
const INSTANT_MS = 400;

export function FileOpsProvider({ children }: { children: ReactNode }) {
  const ask = useDialog();
  const notify = useNotify();
  const [clipboard, setInternalClipboard] = useState<Clipboard | null>(null);
  /** El portapapeles del sistema tiene archivos (copiados aquí o en otra aplicación). */
  const [systemHasFiles, setSystemHasFiles] = useState(false);
  const [transfers, setTransfers] = useState<TransferView[]>([]);
  const listeners = useRef(new Set<(outcome: TransferOutcome) => void>());
  /** Trabajos de «cortar» cuyo éxito vacía el portapapeles, con lo que movieron. */
  const cutJobs = useRef(new Map<number, string[]>());
  const startedAt = useRef(new Map<number, number>());
  /** Resultados de trabajos ya terminados, por si el evento llega antes que su id. */
  const finished = useRef(new Map<number, TransferOutcome>());

  const refreshSystemClipboard = useCallback(() => {
    api.readFileClipboard().then(
      (found) => {
        setSystemHasFiles(!!found && found.paths.length > 0);
        // Si en otra aplicación se copió otra cosa, lo cortado aquí deja de verse atenuado.
        setInternalClipboard((clip) => {
          if (!clip || clip.paths.some(isArchiveLocation)) return clip;
          const kept = found && found.paths.length === clip.paths.length && clip.paths.every((p) => found.paths.includes(p));
          return kept ? clip : null;
        });
      },
      () => setSystemHasFiles(false),
    );
  }, []);

  // Al volver a la ventana se mira si en otra aplicación se copiaron archivos.
  useEffect(() => {
    refreshSystemClipboard();
    const onFocus = () => refreshSystemClipboard();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refreshSystemClipboard]);

  const setClipboard = useCallback(
    (clip: Clipboard | null) => {
      setInternalClipboard(clip);
      // Lo de dentro de un comprimido no existe en disco: solo se pega aquí.
      if (!clip || clip.paths.some(isArchiveLocation)) return;
      api.writeFileClipboard(clip.paths, clip.mode === "cut").then(
        () => setSystemHasFiles(true),
        (e) => notify(errorMessage(e), "error"),
      );
    },
    [notify],
  );

  /** Lo cortado se pega una sola vez: después se vacía, aquí y en el sistema. */
  const finishCut = useCallback((paths: string[]) => {
    setInternalClipboard(null);
    api.clearFileClipboardIf(paths).finally(() => refreshSystemClipboard());
  }, [refreshSystemClipboard]);

  const upsert = useCallback((jobId: number, change: (current: TransferView) => TransferView) => {
    setTransfers((list) => {
      const index = list.findIndex((t) => t.jobId === jobId);
      if (index === -1 && !startedAt.current.has(jobId)) startedAt.current.set(jobId, Date.now());
      const current = index === -1 ? { jobId, progress: null, outcome: null } : list[index];
      const next = change(current);
      if (index === -1) return [...list, next].sort((a, b) => a.jobId - b.jobId);
      const copy = [...list];
      copy[index] = next;
      return copy;
    });
  }, []);

  const dismissTransfer = useCallback((jobId: number) => {
    setTransfers((list) => list.filter((t) => t.jobId !== jobId));
  }, []);

  // Los eventos pueden llegar antes de que `start_transfer` devuelva su id:
  // por eso cada trabajo se crea con el primer dato que llegue, sea cual sea.
  useEffect(() => {
    let disposed = false;
    const unlisteners: (() => void)[] = [];
    const keep = (p: Promise<() => void>) =>
      p.then((unlisten) => {
        if (disposed) unlisten();
        else unlisteners.push(unlisten);
      });

    keep(onTransferProgress((progress) => upsert(progress.jobId, (t) => ({ ...t, progress }))));
    keep(
      onTransferDone((outcome) => {
        finished.current.set(outcome.jobId, outcome);
        upsert(outcome.jobId, (t) => ({ ...t, outcome, mode: t.mode ?? outcome.mode }));
        const moved = cutJobs.current.get(outcome.jobId);
        if (moved && !outcome.error && !outcome.cancelled) finishCut(moved); // Como en el Explorador.
        cutJobs.current.delete(outcome.jobId);
        listeners.current.forEach((listener) => listener(outcome));
        const elapsed = Date.now() - (startedAt.current.get(outcome.jobId) ?? 0);
        startedAt.current.delete(outcome.jobId);
        if (!outcome.error) {
          const quiet = outcome.cancelled || outcome.skipped > 0;
          const delay = quiet ? DISMISS_AFTER_CANCEL_MS : elapsed < INSTANT_MS ? 0 : DISMISS_AFTER_SUCCESS_MS;
          window.setTimeout(() => dismissTransfer(outcome.jobId), delay);
        }
      }),
    );
    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [upsert, dismissTransfer, finishCut]);

  const paste = useCallback(
    async (destination: string) => {
      // Manda el portapapeles del sistema: lo último copiado, aquí o en otra
      // aplicación. Si tiene lo mismo que la app, vale lo de la app (que sabe si
      // se cortó); lo de un comprimido solo existe en la app.
      let clip = clipboard;
      const system = await api.readFileClipboard().catch(() => null);
      if (system && system.paths.length > 0) {
        const same = clip !== null && clip.paths.length === system.paths.length && clip.paths.every((p) => system.paths.includes(p));
        if (!same) clip = { mode: system.cut ? "cut" : "copy", paths: system.paths };
      }
      if (!clip || clip.paths.length === 0) return;
      if (isArchiveLocation(destination)) {
        notify("No se puede pegar dentro de un archivo comprimido: se abre en modo de solo lectura.");
        return;
      }
      try {
        let conflict: ConflictPolicy = "keepBoth";
        const clashes = await api.checkConflicts(clip.paths, destination);
        if (clashes.length > 0) {
          const choice = await ask<ConflictPolicy | "cancel">({
            title: "Reemplazar u omitir archivos",
            warning: true,
            message: (
              <>
                <p>
                  {clashes.length === 1
                    ? `El destino ya tiene un elemento llamado «${clashes[0]}».`
                    : `El destino ya tiene ${clashes.length} elementos con el mismo nombre.`}
                </p>
                {clashes.length > 1 && (
                  <ul className="dialog-list">
                    {clashes.slice(0, 4).map((name) => (
                      <li key={name}>{name}</li>
                    ))}
                    {clashes.length > 4 && <li>y {clashes.length - 4} más…</li>}
                  </ul>
                )}
                <p>Reemplazar sobrescribe los archivos y combina las carpetas.</p>
              </>
            ),
            buttons: [
              { value: "replace", label: "Reemplazar", danger: true },
              { value: "skip", label: "Omitir" },
              { value: "keepBoth", label: "Conservar ambos", primary: true },
              { value: "cancel", label: "Cancelar" },
            ],
          });
          if (!choice || choice === "cancel") return;
          conflict = choice;
        }
        // Copiar desde dentro de un comprimido es extraer esos elementos.
        const fromArchive = parseArchiveLocation(clip.paths[0]);
        const mode: TransferMode = fromArchive ? "extract" : clip.mode === "cut" ? "move" : "copy";
        const jobId = fromArchive
          ? await api.startExtract({ archive: fromArchive.archive, items: clip.paths, destination, conflict })
          : await api.startTransfer({ sources: clip.paths, destination, mode, conflict });
        const early = finished.current.get(jobId);
        if (early) {
          // Terminó antes de que llegara su id: no se vuelve a crear la tarjeta.
          if (mode === "move" && !early.error && !early.cancelled) finishCut(clip.paths);
          return;
        }
        if (mode === "move") cutJobs.current.set(jobId, clip.paths);
        upsert(jobId, (t) => ({ ...t, mode, destination, count: clip.paths.length }));
      } catch (e) {
        notify(errorMessage(e), "error");
      }
    },
    [clipboard, ask, notify, upsert, finishCut],
  );

  const extractAll = useCallback(
    async (archive: string) => {
      try {
        const jobId = await api.startExtract({ archive, items: null, destination: null, conflict: "keepBoth" });
        if (!finished.current.has(jobId)) upsert(jobId, (t) => ({ ...t, mode: "extract" }));
      } catch (e) {
        notify(errorMessage(e), "error");
      }
    },
    [notify, upsert],
  );

  /** Pregunta qué hacer si en el destino ya hay elementos con esos nombres. */
  const askConflict = useCallback(
    async (sources: string[], destination: string): Promise<ConflictPolicy | null> => {
      const clashes = await api.checkConflicts(sources, destination);
      if (clashes.length === 0) return "keepBoth";
      const choice = await ask<ConflictPolicy | "cancel">({
        title: "Reemplazar u omitir archivos",
        warning: true,
        message:
          clashes.length === 1
            ? `El destino ya tiene un elemento llamado «${clashes[0]}».`
            : `El destino ya tiene ${clashes.length} elementos con el mismo nombre.`,
        buttons: [
          { value: "replace", label: "Reemplazar", danger: true },
          { value: "skip", label: "Omitir" },
          { value: "keepBoth", label: "Conservar ambos", primary: true },
          { value: "cancel", label: "Cancelar" },
        ],
      });
      return !choice || choice === "cancel" ? null : choice;
    },
    [ask],
  );

  const transfer = useCallback(
    async (sources: string[], destination: string, mode: "copy" | "move") => {
      if (sources.length === 0) return;
      try {
        const conflict = await askConflict(sources, destination);
        if (!conflict) return;
        const jobId = await api.startTransfer({ sources, destination, mode, conflict });
        if (!finished.current.has(jobId)) upsert(jobId, (t) => ({ ...t, mode, destination, count: sources.length }));
      } catch (e) {
        notify(errorMessage(e), "error");
      }
    },
    [askConflict, notify, upsert],
  );

  const extractHere = useCallback(
    async (archive: string, destination: string) => {
      try {
        const root = await api.listArchive(archiveRoot(archive));
        const items = root.entries.map((e) => e.path);
        if (items.length === 0) return notify("El archivo comprimido está vacío.");
        const conflict = await askConflict(items, destination);
        if (!conflict) return;
        const jobId = await api.startExtract({ archive, items, destination, conflict });
        if (!finished.current.has(jobId)) upsert(jobId, (t) => ({ ...t, mode: "extract", destination, count: items.length }));
      } catch (e) {
        notify(errorMessage(e), "error");
      }
    },
    [askConflict, notify, upsert],
  );

  const extractInto = useCallback(
    async (archive: string, folder: string) => {
      try {
        const jobId = await api.startExtract({ archive, items: null, destination: folder, conflict: "keepBoth" });
        if (!finished.current.has(jobId)) upsert(jobId, (t) => ({ ...t, mode: "extract", destination: folder }));
      } catch (e) {
        notify(errorMessage(e), "error");
      }
    },
    [notify, upsert],
  );

  const compress = useCallback(
    async (request: CompressRequest) => {
      try {
        const jobId = await api.startCompress(request);
        if (!finished.current.has(jobId)) upsert(jobId, (t) => ({ ...t, mode: "compress", count: request.sources.length }));
      } catch (e) {
        notify(errorMessage(e), "error");
      }
    },
    [notify, upsert],
  );

  const cancelTransfer = useCallback(
    (jobId: number) => {
      api.cancelTransfer(jobId).catch((e) => notify(errorMessage(e), "error"));
    },
    [notify],
  );

  const onTransferFinished = useCallback((listener: (outcome: TransferOutcome) => void) => {
    listeners.current.add(listener);
    return () => {
      listeners.current.delete(listener);
    };
  }, []);

  const value = useMemo(
    () => ({
      clipboard,
      setClipboard,
      canPaste: clipboard !== null || systemHasFiles,
      paste,
      transfer,
      extractAll,
      extractHere,
      extractInto,
      compress,
      transfers,
      cancelTransfer,
      dismissTransfer,
      onTransferFinished,
    }),
    [clipboard, setClipboard, systemHasFiles, paste, transfer, extractAll, extractHere, extractInto, compress, transfers, cancelTransfer, dismissTransfer, onTransferFinished],
  );

  return <FileOpsContext.Provider value={value}>{children}</FileOpsContext.Provider>;
}

export function useFileOps(): FileOpsValue {
  const value = useContext(FileOpsContext);
  if (!value) throw new Error("useFileOps debe usarse dentro de <FileOpsProvider>");
  return value;
}

export function describeCount(count: number): string {
  return pluralize(count, "elemento", "elementos");
}
