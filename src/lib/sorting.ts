import { typeInfo } from "./fileTypes";
import type { Entry } from "./types";

export type SortKey = "name" | "modified" | "type" | "size";
export type SortDirection = "asc" | "desc";

export interface SortOrder {
  key: SortKey;
  direction: SortDirection;
}

// Orden «natural» como el Explorador: «archivo2» va antes que «archivo10».
const collator = new Intl.Collator("es", { numeric: true, sensitivity: "base" });

function compareBy(key: SortKey, a: Entry, b: Entry): number {
  switch (key) {
    case "name":
      return collator.compare(a.name, b.name);
    case "modified":
      return (a.modified ?? 0) - (b.modified ?? 0);
    case "type":
      return collator.compare(typeInfo(a).description, typeInfo(b).description);
    case "size":
      return (a.size ?? -1) - (b.size ?? -1);
  }
}

/** Carpetas siempre arriba; el resto según la columna elegida y, a igualdad, por nombre. */
export function sortEntries(entries: Entry[], order: SortOrder): Entry[] {
  const sign = order.direction === "asc" ? 1 : -1;
  return [...entries].sort((a, b) => {
    if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
    const primary = compareBy(order.key, a, b) * sign;
    return primary !== 0 ? primary : collator.compare(a.name, b.name);
  });
}
