import {
  ArrowClockwise20Regular,
  ArrowLeft20Regular,
  ArrowRight20Regular,
  ArrowUp20Regular,
  ChevronRight12Regular,
  Dismiss12Regular,
  Search16Regular,
} from "@fluentui/react-icons";
import { useEffect, useRef, useState, type RefObject } from "react";
import { displayPath, isVirtual, THIS_PC, type Location } from "../lib/locations";
import type { PathSegment } from "../lib/types";
import { usePlaces } from "../state/places";
import { LocationIcon } from "./LocationIcon";

interface NavBarProps {
  location: Location;
  segments: PathSegment[] | null;
  canBack: boolean;
  canForward: boolean;
  canUp: boolean;
  onBack: () => void;
  onForward: () => void;
  onUp: () => void;
  onRefresh: () => void;
  onNavigate: (location: Location) => void;
  onSubmitAddress: (text: string) => void;
  editingAddress: boolean;
  setEditingAddress: (editing: boolean) => void;
  query: string;
  onQueryChange: (query: string) => void;
  searchRef: RefObject<HTMLInputElement | null>;
}

export function NavBar(props: NavBarProps) {
  const { labelFor } = usePlaces();
  const label = labelFor(props.location);
  const searchable = !isVirtual(props.location);

  return (
    <nav className="navbar" aria-label="Navegación">
      <button type="button" className="icon-button" aria-label="Atrás" title="Atrás (Alt+Flecha izquierda)" disabled={!props.canBack} onClick={props.onBack}>
        <ArrowLeft20Regular />
      </button>
      <button type="button" className="icon-button" aria-label="Adelante" title="Adelante (Alt+Flecha derecha)" disabled={!props.canForward} onClick={props.onForward}>
        <ArrowRight20Regular />
      </button>
      <button type="button" className="icon-button" aria-label="Subir" title="Subir un nivel (Alt+Flecha arriba)" disabled={!props.canUp} onClick={props.onUp}>
        <ArrowUp20Regular />
      </button>
      <button type="button" className="icon-button" aria-label="Actualizar" title="Actualizar (F5)" onClick={props.onRefresh}>
        <ArrowClockwise20Regular />
      </button>

      <AddressBar {...props} />

      <label className={`searchbox${searchable ? "" : " searchbox--disabled"}`}>
        <input
          ref={props.searchRef}
          type="search"
          value={props.query}
          disabled={!searchable}
          placeholder={`Buscar en ${label}`}
          aria-label={`Buscar en ${label}`}
          title={
            searchable
              ? "Filtra por nombre los elementos de esta carpeta. La búsqueda en subcarpetas llegará en la fase de búsqueda."
              : "La búsqueda en esta vista llegará en la fase de búsqueda."
          }
          spellCheck={false}
          onChange={(e) => props.onQueryChange(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") {
              props.onQueryChange("");
              e.currentTarget.blur();
            }
          }}
        />
        {props.query ? (
          <button type="button" className="searchbox-clear" aria-label="Borrar búsqueda" onClick={() => props.onQueryChange("")}>
            <Dismiss12Regular />
          </button>
        ) : (
          <Search16Regular className="searchbox-icon" aria-hidden />
        )}
      </label>
    </nav>
  );
}

function AddressBar({ location, segments, onNavigate, onSubmitAddress, editingAddress, setEditingAddress }: NavBarProps) {
  const { labelFor } = usePlaces();
  const inputRef = useRef<HTMLInputElement>(null);
  const [text, setText] = useState("");
  const virtual = isVirtual(location);

  useEffect(() => {
    if (!editingAddress) return;
    setText(virtual ? labelFor(location) : displayPath(location));
    requestAnimationFrame(() => inputRef.current?.select());
  }, [editingAddress, location, virtual, labelFor]);

  if (editingAddress) {
    return (
      <div className="address address--editing">
        <input
          ref={inputRef}
          className="address-input"
          value={text}
          aria-label="Dirección"
          spellCheck={false}
          autoFocus
          onChange={(e) => setText(e.target.value)}
          onBlur={() => setEditingAddress(false)}
          onKeyDown={(e) => {
            if (e.key === "Enter") {
              e.preventDefault();
              setEditingAddress(false);
              onSubmitAddress(text);
            } else if (e.key === "Escape") {
              e.preventDefault();
              setEditingAddress(false);
            }
          }}
        />
      </div>
    );
  }

  // Las rutas reales cuelgan de «Este equipo», igual que en el Explorador.
  const crumbs: { label: string; target: Location }[] = virtual
    ? [{ label: labelFor(location), target: location }]
    : [
        { label: labelFor(THIS_PC), target: THIS_PC },
        ...(segments ?? [{ name: location, path: location }]).map((s) => ({
          label: labelFor(s.path),
          target: s.path,
        })),
      ];

  return (
    <div
      className="address"
      role="group"
      aria-label="Barra de direcciones"
      title={virtual ? undefined : displayPath(location)}
      onClick={(e) => {
        if (e.target === e.currentTarget || (e.target as HTMLElement).classList.contains("address-crumbs")) {
          setEditingAddress(true);
        }
      }}
    >
      <span className="address-icon">
        <LocationIcon location={location} />
      </span>
      <div className="address-crumbs">
        <span className="address-crumbs-inner">
          {crumbs.map((crumb, i) => (
            <span key={crumb.target + i} className="crumb">
              <ChevronRight12Regular className="crumb-separator" aria-hidden />
              <button
                type="button"
                className="crumb-button"
                aria-current={i === crumbs.length - 1 ? "location" : undefined}
                onClick={() => onNavigate(crumb.target)}
              >
                {crumb.label}
              </button>
            </span>
          ))}
        </span>
      </div>
    </div>
  );
}
