import { Dismiss16Regular, ErrorCircle20Regular, Info20Regular } from "@fluentui/react-icons";
import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";

type Tone = "info" | "error";

interface Toast {
  id: number;
  message: string;
  tone: Tone;
}

const ToastContext = createContext<((message: string, tone?: Tone) => void) | null>(null);
/** Hueco encima de los avisos donde otros componentes (el progreso de copias) se montan con un portal. */
const SlotContext = createContext<HTMLElement | null>(null);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [slot, setSlot] = useState<HTMLElement | null>(null);
  const nextId = useRef(0);

  const dismiss = useCallback((id: number) => {
    setToasts((list) => list.filter((t) => t.id !== id));
  }, []);

  const notify = useCallback(
    (message: string, tone: Tone = "info") => {
      nextId.current += 1;
      const id = nextId.current;
      setToasts((list) => [...list.slice(-2), { id, message, tone }]);
      window.setTimeout(() => dismiss(id), tone === "error" ? 7000 : 4000);
    },
    [dismiss],
  );

  const value = useMemo(() => notify, [notify]);

  return (
    <ToastContext.Provider value={value}>
      <SlotContext.Provider value={slot}>{children}</SlotContext.Provider>
      <div className="toasts" aria-live="polite">
        <div ref={setSlot} className="toasts-slot" />
        {toasts.map((toast) => (
          <div key={toast.id} className={`toast toast--${toast.tone}`} role={toast.tone === "error" ? "alert" : "status"}>
            <span className="toast-icon" aria-hidden>
              {toast.tone === "error" ? <ErrorCircle20Regular /> : <Info20Regular />}
            </span>
            <span className="toast-message">{toast.message}</span>
            <button type="button" className="icon-button toast-close" aria-label="Cerrar aviso" onClick={() => dismiss(toast.id)}>
              <Dismiss16Regular />
            </button>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

export function useNotify() {
  const notify = useContext(ToastContext);
  if (!notify) throw new Error("useNotify debe usarse dentro de <ToastProvider>");
  return notify;
}

export function useToastSlot(): HTMLElement | null {
  return useContext(SlotContext);
}
