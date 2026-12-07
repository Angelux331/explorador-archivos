import {
  Add20Regular,
  AppsList20Regular,
  ArrowSort20Regular,
  ChevronDown12Regular,
  ClipboardPaste20Regular,
  Copy20Regular,
  Cut20Regular,
  Delete20Regular,
  DocumentAdd20Regular,
  FolderAdd20Regular,
  FolderZip20Regular,
  Grid20Regular,
  Grid28Regular,
  MoreHorizontal20Regular,
  Options20Regular,
  Rename20Regular,
  Share20Regular,
  Square20Regular,
  TextBulletListLtr20Regular,
} from "@fluentui/react-icons";
import type { MouseEvent as ReactMouseEvent, ReactElement, ReactNode } from "react";
import type { ViewMode } from "../lib/prefs";
import type { SortKey, SortOrder } from "../lib/sorting";
import { useMenu, type MenuEntry } from "./Menu";

export const SORT_LABELS: Record<SortKey, string> = {
  name: "Nombre",
  modified: "Fecha de modificación",
  type: "Tipo",
  size: "Tamaño",
};

export const VIEW_LABELS: Record<ViewMode, string> = {
  xlarge: "Iconos muy grandes",
  large: "Iconos grandes",
  medium: "Iconos medianos",
  details: "Detalles",
};

export const VIEW_ICONS: Record<ViewMode, ReactElement> = {
  xlarge: <Square20Regular />,
  large: <Grid28Regular />,
  medium: <Grid20Regular />,
  details: <TextBulletListLtr20Regular />,
};

export const VIEW_SHORTCUTS: Record<ViewMode, string> = {
  xlarge: "Ctrl+Mayús+1",
  large: "Ctrl+Mayús+2",
  medium: "Ctrl+Mayús+3",
  details: "Ctrl+Mayús+6",
};

export const READ_ONLY_ARCHIVE = "Los archivos comprimidos se abren en modo de solo lectura. Usa Copiar o Extraer todo.";

/** Acciones de archivo que comparten la barra de comandos y los menús contextuales. */
export interface FileActions {
  newFolder: () => void;
  newTextFile: () => void;
  cut: () => void;
  copy: () => void;
  paste: () => void;
  rename: () => void;
  trash: () => void;
  extractAll: () => void;
}

interface CommandBarProps {
  inFolder: boolean;
  selectionCount: number;
  canPaste: boolean;
  /** Dentro de un comprimido: solo se puede copiar y extraer. */
  readOnly: boolean;
  /** Hay un comprimido que extraer (el actual o el seleccionado). */
  canExtract: boolean;
  actions: FileActions;
  viewMode: ViewMode;
  onViewMode: (mode: ViewMode) => void;
  sort: SortOrder;
  onSort: (sort: SortOrder) => void;
  showHidden: boolean;
  onToggleHidden: () => void;
  onSelectAll: () => void;
  onSelectNone: () => void;
  onInvertSelection: () => void;
  onCopyPath: () => void;
  onOptions: () => void;
  /** Propiedades de lo seleccionado o, sin selección, de la carpeta abierta. */
  onProperties: () => void;
  /** Formas de compartir lo seleccionado, o por qué no se puede. */
  share: { entries?: () => MenuEntry[]; reason?: string };
}

export function newMenuEntries(actions: FileActions): MenuEntry[] {
  return [
    { kind: "item", label: "Carpeta", icon: <FolderAdd20Regular />, shortcut: "Ctrl+Mayús+N", onSelect: actions.newFolder },
    { kind: "item", label: "Documento de texto", icon: <DocumentAdd20Regular />, onSelect: actions.newTextFile },
  ];
}

export function sortMenuEntries(sort: SortOrder, onSort: (sort: SortOrder) => void): MenuEntry[] {
  return [
    ...(Object.keys(SORT_LABELS) as SortKey[]).map(
      (key): MenuEntry => ({
        kind: "item",
        label: SORT_LABELS[key],
        checked: sort.key === key,
        onSelect: () => onSort({ ...sort, key }),
      }),
    ),
    { kind: "separator" },
    { kind: "item", label: "Ascendente", checked: sort.direction === "asc", onSelect: () => onSort({ ...sort, direction: "asc" }) },
    { kind: "item", label: "Descendente", checked: sort.direction === "desc", onSelect: () => onSort({ ...sort, direction: "desc" }) },
  ];
}

export function viewMenuEntries(
  viewMode: ViewMode,
  onViewMode: (mode: ViewMode) => void,
  showHidden: boolean,
  onToggleHidden: () => void,
): MenuEntry[] {
  return [
    ...(Object.keys(VIEW_LABELS) as ViewMode[]).map(
      (mode): MenuEntry => ({
        kind: "item",
        label: VIEW_LABELS[mode],
        icon: VIEW_ICONS[mode],
        shortcut: VIEW_SHORTCUTS[mode],
        checked: viewMode === mode,
        onSelect: () => onViewMode(mode),
      }),
    ),
    { kind: "separator" },
    { kind: "item", label: "Elementos ocultos", checked: showHidden, onSelect: onToggleHidden },
  ];
}

export function CommandBar(props: CommandBarProps) {
  const menu = useMenu();
  const { inFolder, selectionCount, actions, readOnly } = props;
  const hasSelection = inFolder && selectionCount > 0;
  const lockedTitle = readOnly ? READ_ONLY_ARCHIVE : undefined;

  const dropdown = (label: string, entries: () => MenuEntry[]) => (e: ReactMouseEvent<HTMLButtonElement>) =>
    menu.toggle({
      label,
      entries: entries(),
      anchor: { type: "below", rect: e.currentTarget.getBoundingClientRect() },
      owner: e.currentTarget,
    });

  return (
    <div className="commandbar" role="toolbar" aria-label="Comandos">
      <CommandButton
        icon={<Add20Regular />}
        label="Nuevo"
        dropdown
        disabled={!inFolder || readOnly}
        title={lockedTitle}
        onClick={dropdown("Nuevo", () => newMenuEntries(actions))}
      />
      <span className="commandbar-separator" aria-hidden />
      <CommandButton
        icon={<Cut20Regular />}
        label="Cortar (Ctrl+X)"
        iconOnly
        disabled={!hasSelection || readOnly}
        title={lockedTitle}
        onClick={actions.cut}
      />
      <CommandButton icon={<Copy20Regular />} label="Copiar (Ctrl+C)" iconOnly disabled={!hasSelection} onClick={actions.copy} />
      <CommandButton
        icon={<ClipboardPaste20Regular />}
        label="Pegar (Ctrl+V)"
        iconOnly
        disabled={!inFolder || !props.canPaste || readOnly}
        title={lockedTitle}
        onClick={actions.paste}
      />
      <CommandButton
        icon={<Rename20Regular />}
        label="Cambiar nombre (F2)"
        iconOnly
        disabled={!inFolder || selectionCount !== 1 || readOnly}
        title={lockedTitle}
        onClick={actions.rename}
      />
      <CommandButton
        icon={<Share20Regular />}
        label="Compartir"
        iconOnly
        dropdown={!!props.share.entries}
        disabled={!props.share.entries}
        title={props.share.reason ?? "Compartir"}
        onClick={props.share.entries ? dropdown("Compartir", props.share.entries) : undefined}
      />
      <CommandButton
        icon={<Delete20Regular />}
        label="Eliminar (Supr)"
        iconOnly
        disabled={!hasSelection || readOnly}
        title={lockedTitle ?? "Enviar a la papelera (Supr). Mayús+Supr elimina de forma permanente."}
        onClick={actions.trash}
      />
      {props.canExtract && (
        <>
          <span className="commandbar-separator" aria-hidden />
          <CommandButton icon={<FolderZip20Regular />} label="Extraer todo" onClick={actions.extractAll} />
        </>
      )}
      <span className="commandbar-separator" aria-hidden />
      <CommandButton
        icon={<ArrowSort20Regular />}
        label="Ordenar"
        dropdown
        disabled={!inFolder}
        onClick={dropdown("Ordenar", () => sortMenuEntries(props.sort, props.onSort))}
      />
      <CommandButton
        icon={VIEW_ICONS[props.viewMode]}
        label="Ver"
        dropdown
        disabled={!inFolder}
        onClick={dropdown("Ver", () => viewMenuEntries(props.viewMode, props.onViewMode, props.showHidden, props.onToggleHidden))}
      />
      <span className="commandbar-spacer" />
      <CommandButton
        icon={<MoreHorizontal20Regular />}
        label="Ver más"
        iconOnly
        onClick={dropdown("Más opciones", () => [
          { kind: "item", label: "Seleccionar todo", icon: <AppsList20Regular />, shortcut: "Ctrl+A", disabled: !inFolder, onSelect: props.onSelectAll },
          { kind: "item", label: "No seleccionar nada", disabled: !inFolder || selectionCount === 0, onSelect: props.onSelectNone },
          { kind: "item", label: "Invertir selección", disabled: !inFolder, onSelect: props.onInvertSelection },
          { kind: "separator" },
          { kind: "item", label: "Copiar como ruta", shortcut: "Ctrl+Mayús+C", disabled: !inFolder, onSelect: props.onCopyPath },
          { kind: "item", label: "Propiedades", shortcut: "Alt+Entrar", disabled: !inFolder, onSelect: props.onProperties },
          { kind: "separator" },
          { kind: "item", label: "Opciones…", icon: <Options20Regular />, shortcut: "Ctrl+,", onSelect: props.onOptions },
        ])}
      />
    </div>
  );
}

interface CommandButtonProps {
  icon: ReactNode;
  label: string;
  iconOnly?: boolean;
  dropdown?: boolean;
  disabled?: boolean;
  title?: string;
  onClick?: (e: ReactMouseEvent<HTMLButtonElement>) => void;
}

function CommandButton({ icon, label, iconOnly, dropdown, disabled, title, onClick }: CommandButtonProps) {
  return (
    <button
      type="button"
      className={`command${iconOnly ? " command--icon" : ""}`}
      aria-label={label}
      aria-haspopup={dropdown ? "menu" : undefined}
      aria-disabled={disabled || undefined}
      title={title ?? label}
      onClick={(e) => {
        if (!disabled) onClick?.(e);
      }}
    >
      {icon}
      {!iconOnly && <span className="command-label">{label}</span>}
      {dropdown && <ChevronDown12Regular className="command-chevron" />}
    </button>
  );
}
