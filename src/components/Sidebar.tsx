import {
  ChevronRight12Regular,
  Desktop20Regular,
  Globe20Regular,
  HardDrive20Regular,
  Home20Regular,
  UsbStick20Regular,
} from "@fluentui/react-icons";
import { useState, type ReactNode } from "react";
import { HOME, THIS_PC, isVirtual, type Location } from "../lib/locations";
import { KNOWN_FOLDER_LABELS, usePlaces } from "../state/places";
import { KNOWN_FOLDER_ICONS } from "./LocationIcon";

interface SidebarProps {
  location: Location;
  onNavigate: (location: Location) => void;
  onOpenInNewTab: (location: Location) => void;
}

export function Sidebar({ location, onNavigate, onOpenInNewTab }: SidebarProps) {
  const { knownFolders, drives } = usePlaces();
  const [pcExpanded, setPcExpanded] = useState(true);

  const item = (target: Location, label: string, icon: ReactNode, indent = 0) => (
    <SidebarItem
      key={target}
      label={label}
      icon={icon}
      indent={indent}
      active={location === target}
      dropPath={isVirtual(target) ? undefined : target}
      onClick={() => onNavigate(target)}
      onMiddleClick={() => onOpenInNewTab(target)}
    />
  );

  const folders = [...knownFolders].sort((a, b) => (a.id === "home" ? 1 : b.id === "home" ? -1 : 0));

  return (
    <aside className="sidebar" aria-label="Panel de navegación">
      <div className="sidebar-group">{item(HOME, "Inicio", <Home20Regular />)}</div>

      <div className="sidebar-group" role="group" aria-label="Acceso rápido">
        {folders.map((f) =>
          item(f.path, f.id === "home" ? f.folderName : KNOWN_FOLDER_LABELS[f.id], KNOWN_FOLDER_ICONS[f.id]),
        )}
      </div>

      <div className="sidebar-group">
        <div className="sidebar-row">
          <button
            type="button"
            className="sidebar-expander"
            aria-label={pcExpanded ? "Contraer Este equipo" : "Expandir Este equipo"}
            aria-expanded={pcExpanded}
            onClick={() => setPcExpanded((v) => !v)}
          >
            <ChevronRight12Regular className={`sidebar-chevron${pcExpanded ? " is-open" : ""}`} />
          </button>
          {item(THIS_PC, "Este equipo", <Desktop20Regular />)}
        </div>
        {pcExpanded &&
          drives.map((d) =>
            item(d.mountPoint, d.label, d.removable ? <UsbStick20Regular /> : <HardDrive20Regular />, 1),
          )}
        <SidebarItem
          label="Red"
          icon={<Globe20Regular />}
          disabled
          title="Pendiente: requiere integración con SMB (Windows) o gvfs y Avahi (Linux)."
        />
      </div>
    </aside>
  );
}

interface SidebarItemProps {
  label: string;
  icon: ReactNode;
  indent?: number;
  active?: boolean;
  disabled?: boolean;
  title?: string;
  onClick?: () => void;
  onMiddleClick?: () => void;
  /** Carpeta en la que se puede soltar lo que se arrastra. */
  dropPath?: string;
}

function SidebarItem({ label, icon, indent = 0, active, disabled, title, onClick, onMiddleClick, dropPath }: SidebarItemProps) {
  return (
    <button
      type="button"
      className={`sidebar-item${active ? " sidebar-item--active" : ""}`}
      style={{ paddingInlineStart: 28 + indent * 16 }}
      aria-current={active ? "location" : undefined}
      aria-disabled={disabled || undefined}
      data-drop-path={disabled ? undefined : dropPath}
      title={title ?? label}
      onClick={() => {
        if (!disabled) onClick?.();
      }}
      onMouseDown={(e) => {
        if (e.button === 1 && !disabled && onMiddleClick) {
          e.preventDefault();
          onMiddleClick();
        }
      }}
    >
      <span className="sidebar-icon" aria-hidden>
        {icon}
      </span>
      <span className="sidebar-label">{label}</span>
    </button>
  );
}
