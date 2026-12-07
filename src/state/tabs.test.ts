import { describe, expect, it } from "vitest";
import { HOME, THIS_PC } from "../lib/locations";
import { activeTab, currentLocation, initialTabs, tabsReducer, type TabsState } from "./tabs";

const go = (state: TabsState, location: string) =>
  tabsReducer(state, { type: "navigate", location });

describe("historial por pestaña", () => {
  it("atrás y adelante recorren el historial", () => {
    let s = initialTabs();
    s = go(s, "/home");
    s = go(s, "/home/ana");
    s = tabsReducer(s, { type: "back" });
    expect(currentLocation(activeTab(s))).toBe("/home");
    s = tabsReducer(s, { type: "forward" });
    expect(currentLocation(activeTab(s))).toBe("/home/ana");
  });

  it("navegar tras volver atrás descarta el historial adelante", () => {
    let s = initialTabs();
    s = go(s, "/a");
    s = go(s, "/b");
    s = tabsReducer(s, { type: "back" });
    s = go(s, "/c");
    const tab = activeTab(s);
    expect(tab.history).toEqual([HOME, "/a", "/c"]);
    expect(tab.index).toBe(2);
  });

  it("navegar a la ubicación actual no duplica la entrada", () => {
    let s = go(initialTabs(), "/a");
    s = go(s, "/a");
    expect(activeTab(s).history).toEqual([HOME, "/a"]);
  });

  it("los límites del historial no se rebasan", () => {
    let s = initialTabs();
    s = tabsReducer(s, { type: "back" });
    s = tabsReducer(s, { type: "forward" });
    expect(activeTab(s).index).toBe(0);
  });
});

describe("pestañas", () => {
  it("cada pestaña conserva su propio historial", () => {
    let s = go(initialTabs(), "/a");
    s = tabsReducer(s, { type: "newTab", location: THIS_PC });
    s = go(s, "/b");
    expect(activeTab(s).history).toEqual([THIS_PC, "/b"]);
    s = tabsReducer(s, { type: "activateOffset", offset: -1 });
    expect(activeTab(s).history).toEqual([HOME, "/a"]);
  });

  it("una pestaña nueva en segundo plano no cambia la activa", () => {
    const s0 = initialTabs();
    const s = tabsReducer(s0, { type: "newTab", location: "/x", activate: false });
    expect(s.tabs).toHaveLength(2);
    expect(s.activeId).toBe(s0.activeId);
  });

  it("cerrar la pestaña activa activa la vecina", () => {
    let s = initialTabs(["/a", "/b", "/c"], 1);
    s = tabsReducer(s, { type: "closeTab", id: s.activeId });
    expect(s.tabs.map((t) => currentLocation(t))).toEqual(["/a", "/c"]);
    expect(currentLocation(activeTab(s))).toBe("/c");
  });

  it("la última pestaña no se cierra desde el estado", () => {
    const s = initialTabs();
    expect(tabsReducer(s, { type: "closeTab", id: s.activeId })).toBe(s);
  });

  it("duplicar copia el historial completo", () => {
    let s = go(go(initialTabs(), "/a"), "/b");
    s = tabsReducer(s, { type: "back" });
    const original = activeTab(s);
    s = tabsReducer(s, { type: "duplicate", id: original.id });
    const copy = activeTab(s);
    expect(copy.id).not.toBe(original.id);
    expect(copy.history).toEqual(original.history);
    expect(copy.index).toBe(original.index);
  });
});
