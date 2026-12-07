import { HOME, type Location } from "../lib/locations";

/** Cada pestaña tiene su propio historial, como en el Explorador. */
export interface Tab {
  id: string;
  history: Location[];
  index: number;
}

export interface TabsState {
  tabs: Tab[];
  activeId: string;
}

export type TabsAction =
  | { type: "navigate"; location: Location }
  | { type: "back" }
  | { type: "forward" }
  | { type: "newTab"; location?: Location; activate?: boolean }
  | { type: "closeTab"; id: string }
  | { type: "activate"; id: string }
  | { type: "activateOffset"; offset: number }
  | { type: "duplicate"; id: string };

let counter = 0;
const newId = () => `tab-${Date.now().toString(36)}-${(counter++).toString(36)}`;

function makeTab(location: Location): Tab {
  return { id: newId(), history: [location], index: 0 };
}

export function initialTabs(locations: Location[] = [HOME], activeIndex = 0): TabsState {
  const tabs = (locations.length ? locations : [HOME]).map(makeTab);
  return { tabs, activeId: tabs[Math.min(activeIndex, tabs.length - 1)].id };
}

export function currentLocation(tab: Tab): Location {
  return tab.history[tab.index];
}

export function activeTab(state: TabsState): Tab {
  return state.tabs.find((t) => t.id === state.activeId) ?? state.tabs[0];
}

function updateActive(state: TabsState, change: (tab: Tab) => Tab): TabsState {
  return {
    ...state,
    tabs: state.tabs.map((t) => (t.id === state.activeId ? change(t) : t)),
  };
}

export function tabsReducer(state: TabsState, action: TabsAction): TabsState {
  switch (action.type) {
    case "navigate":
      return updateActive(state, (tab) => {
        if (currentLocation(tab) === action.location) return tab;
        // Navegar desde un punto intermedio descarta el historial «adelante».
        const history = [...tab.history.slice(0, tab.index + 1), action.location];
        return { ...tab, history, index: history.length - 1 };
      });

    case "back":
      return updateActive(state, (tab) =>
        tab.index > 0 ? { ...tab, index: tab.index - 1 } : tab,
      );

    case "forward":
      return updateActive(state, (tab) =>
        tab.index < tab.history.length - 1 ? { ...tab, index: tab.index + 1 } : tab,
      );

    case "newTab": {
      const tab = makeTab(action.location ?? HOME);
      const at = state.tabs.findIndex((t) => t.id === state.activeId) + 1;
      const tabs = [...state.tabs.slice(0, at), tab, ...state.tabs.slice(at)];
      return { tabs, activeId: action.activate === false ? state.activeId : tab.id };
    }

    case "duplicate": {
      const source = state.tabs.find((t) => t.id === action.id);
      if (!source) return state;
      const copy: Tab = { ...source, id: newId(), history: [...source.history] };
      const at = state.tabs.indexOf(source) + 1;
      return { tabs: [...state.tabs.slice(0, at), copy, ...state.tabs.slice(at)], activeId: copy.id };
    }

    case "closeTab": {
      // La última pestaña no se cierra aquí: cerrarla equivale a cerrar la ventana.
      if (state.tabs.length <= 1) return state;
      const index = state.tabs.findIndex((t) => t.id === action.id);
      if (index === -1) return state;
      const tabs = state.tabs.filter((t) => t.id !== action.id);
      const activeId =
        state.activeId === action.id ? tabs[Math.min(index, tabs.length - 1)].id : state.activeId;
      return { tabs, activeId };
    }

    case "activate":
      return state.tabs.some((t) => t.id === action.id) ? { ...state, activeId: action.id } : state;

    case "activateOffset": {
      const index = state.tabs.findIndex((t) => t.id === state.activeId);
      const next = (index + action.offset + state.tabs.length) % state.tabs.length;
      return { ...state, activeId: state.tabs[next].id };
    }
  }
}
