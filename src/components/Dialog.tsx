import { Warning24Regular } from "@fluentui/react-icons";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";

export interface DialogButton<T extends string> {
  value: T;
  label: string;
  primary?: boolean;
  /** Botón destructivo: se dibuja con el color de peligro. */
  danger?: boolean;
  /** Recibe el foco al abrir (por defecto, el principal). */
  focus?: boolean;
}

export interface DialogOptions<T extends string> {
  title: string;
  message: ReactNode;
  buttons: DialogButton<T>[];
  warning?: boolean;
}

type Ask = <T extends string>(options: DialogOptions<T>) => Promise<T | null>;

const DialogContext = createContext<Ask | null>(null);

interface OpenDialog {
  options: DialogOptions<string>;
  resolve: (value: string | null) => void;
}

/** Diálogos modales de confirmación. `ask` devuelve el botón pulsado o null si se cancela. */
export function DialogProvider({ children }: { children: ReactNode }) {
  const [dialog, setDialog] = useState<OpenDialog | null>(null);

  const ask = useCallback<Ask>(
    (options) =>
      new Promise((resolve) => {
        setDialog({ options, resolve: resolve as (value: string | null) => void });
      }),
    [],
  );

  const close = (value: string | null) => {
    dialog?.resolve(value);
    setDialog(null);
  };

  return (
    <DialogContext.Provider value={ask}>
      {children}
      {dialog && <DialogView options={dialog.options} onClose={close} />}
    </DialogContext.Provider>
  );
}

export function useDialog(): Ask {
  const ask = useContext(DialogContext);
  if (!ask) throw new Error("useDialog debe usarse dentro de <DialogProvider>");
  return ask;
}

function DialogView({ options, onClose }: { options: DialogOptions<string>; onClose: (value: string | null) => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const previousFocus = useRef<Element | null>(null);

  useEffect(() => {
    previousFocus.current = document.activeElement;
    const root = ref.current;
    (root?.querySelector<HTMLButtonElement>("[data-focus='true']") ?? root?.querySelector<HTMLButtonElement>("[data-primary='true']"))?.focus();
    return () => (previousFocus.current as HTMLElement | null)?.focus?.();
  }, []);

  // El foco no sale del diálogo mientras está abierto.
  const onKeyDown = (e: KeyboardEvent) => {
    e.stopPropagation();
    if (e.key === "Escape") {
      e.preventDefault();
      onClose(null);
      return;
    }
    if (e.key !== "Tab") return;
    const buttons = Array.from(ref.current?.querySelectorAll<HTMLButtonElement>("button") ?? []);
    if (buttons.length === 0) return;
    const index = buttons.indexOf(document.activeElement as HTMLButtonElement);
    const next = e.shiftKey ? (index <= 0 ? buttons.length - 1 : index - 1) : (index + 1) % buttons.length;
    buttons[next].focus();
    e.preventDefault();
  };

  return (
    <div className="dialog-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose(null)}>
      <div
        ref={ref}
        className="dialog"
        role="alertdialog"
        aria-modal="true"
        aria-labelledby="dialog-title"
        aria-describedby="dialog-message"
        onKeyDown={onKeyDown}
      >
        <div className="dialog-body">
          {options.warning && <Warning24Regular className="dialog-icon" aria-hidden />}
          <div>
            <h2 id="dialog-title" className="dialog-title">
              {options.title}
            </h2>
            <div id="dialog-message" className="dialog-message">
              {options.message}
            </div>
          </div>
        </div>
        <div className="dialog-actions">
          {options.buttons.map((button) => (
            <button
              key={button.value}
              type="button"
              data-primary={button.primary ? "true" : undefined}
              data-focus={button.focus ? "true" : undefined}
              className={`button${button.primary ? " button--primary" : ""}${button.danger ? " button--danger" : ""}`}
              onClick={() => onClose(button.value)}
            >
              {button.label}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
