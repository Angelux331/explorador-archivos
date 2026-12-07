import { Add16Regular, Dismiss12Regular } from "@fluentui/react-icons";
import type { Dispatch } from "react";
import { currentLocation, type TabsAction, type TabsState } from "../state/tabs";
import { usePlaces } from "../state/places";
import { LocationIcon } from "./LocationIcon";
import { useMenu } from "./Menu";
import { WindowControls } from "./WindowControls";

interface TitleBarProps {
  state: TabsState;
  dispatch: Dispatch<TabsAction>;
  onCloseTab: (id: string) => void;
}

/** Como en Windows 11, las pestañas ocupan la barra de título junto a los controles de ventana. */
export function TitleBar({ state, dispatch, onCloseTab }: TitleBarProps) {
  const { labelFor } = usePlaces();
  const menu = useMenu();

  return (
    <header className="titlebar">
      <div className="tabstrip" role="tablist" aria-label="Pestañas" data-tauri-drag-region>
        {state.tabs.map((tab) => {
          const location = currentLocation(tab);
          const label = labelFor(location);
          const active = tab.id === state.activeId;
          return (
            <div
              key={tab.id}
              role="tab"
              aria-selected={active}
              tabIndex={active ? 0 : -1}
              className={`tab${active ? " tab--active" : ""}`}
              title={label}
              onClick={() => dispatch({ type: "activate", id: tab.id })}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") dispatch({ type: "activate", id: tab.id });
              }}
              onMouseDown={(e) => {
                // Clic central cierra la pestaña, como en el Explorador y los navegadores.
                if (e.button === 1) {
                  e.preventDefault();
                  onCloseTab(tab.id);
                }
              }}
              onContextMenu={(e) => {
                e.preventDefault();
                menu.open({
                  label: "Opciones de pestaña",
                  anchor: { type: "point", x: e.clientX, y: e.clientY },
                  entries: [
                    { kind: "item", label: "Nueva pestaña", shortcut: "Ctrl+T", onSelect: () => dispatch({ type: "newTab" }) },
                    { kind: "item", label: "Duplicar pestaña", onSelect: () => dispatch({ type: "duplicate", id: tab.id }) },
                    { kind: "separator" },
                    { kind: "item", label: "Cerrar pestaña", shortcut: "Ctrl+W", onSelect: () => onCloseTab(tab.id) },
                  ],
                });
              }}
            >
              <LocationIcon location={location} />
              <span className="tab-label">{label}</span>
              <button
                type="button"
                className="tab-close"
                aria-label={`Cerrar ${label}`}
                title="Cerrar pestaña (Ctrl+W)"
                tabIndex={-1}
                onClick={(e) => {
                  e.stopPropagation();
                  onCloseTab(tab.id);
                }}
              >
                <Dismiss12Regular />
              </button>
            </div>
          );
        })}
        <button
          type="button"
          className="tab-new icon-button"
          aria-label="Nueva pestaña"
          title="Nueva pestaña (Ctrl+T)"
          onClick={() => dispatch({ type: "newTab" })}
        >
          <Add16Regular />
        </button>
        <div className="titlebar-drag" data-tauri-drag-region />
      </div>
      <WindowControls />
    </header>
  );
}
