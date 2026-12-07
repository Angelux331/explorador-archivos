import { describe, expect, it } from "vitest";
import { formatBytes, formatSizeColumn } from "./format";
import {
  archiveRoot,
  baseName,
  displayPath,
  HOME,
  isArchiveFile,
  parentLocation,
  parentPath,
  parseArchiveLocation,
  splitArchivePath,
  THIS_PC,
  virtualFromInput,
} from "./locations";
import { ICON_SIZES, ICON_STEPS, modeForSize, stepView, viewFromMenu } from "./prefs";
import { sortEntries } from "./sorting";
import type { Entry } from "./types";

function entry(name: string, extra: Partial<Entry> = {}): Entry {
  return {
    name,
    path: `/x/${name}`,
    isDir: false,
    isSymlink: false,
    size: 0,
    modified: 0,
    created: null,
    accessed: null,
    extension: name.includes(".") ? name.split(".").pop()!.toLowerCase() : null,
    hidden: false,
    readonly: false,
    ...extra,
  };
}

describe("ordenación", () => {
  it("carpetas primero y orden natural de números", () => {
    const sorted = sortEntries(
      [entry("archivo10.txt"), entry("Zeta", { isDir: true, size: null }), entry("archivo2.txt")],
      { key: "name", direction: "asc" },
    );
    expect(sorted.map((e) => e.name)).toEqual(["Zeta", "archivo2.txt", "archivo10.txt"]);
  });

  it("descendente invierte archivos pero las carpetas siguen arriba", () => {
    const sorted = sortEntries(
      [entry("a.txt", { size: 10 }), entry("b.txt", { size: 99 }), entry("Dir", { isDir: true, size: null })],
      { key: "size", direction: "desc" },
    );
    expect(sorted.map((e) => e.name)).toEqual(["Dir", "b.txt", "a.txt"]);
  });
});

describe("formato", () => {
  it("la columna de tamaño redondea a KB hacia arriba", () => {
    expect(formatSizeColumn(1)).toBe("1 KB");
    expect(formatSizeColumn(0)).toBe("0 KB");
    expect(formatSizeColumn(null)).toBe("");
  });

  it("tamaños legibles", () => {
    expect(formatBytes(512)).toBe("512 bytes");
    expect(formatBytes(1536)).toBe("1,5 KB");
  });
});

describe("ubicaciones", () => {
  it("nombre base con ambos separadores", () => {
    expect(baseName("/home/ana/Descargas")).toBe("Descargas");
    expect(baseName("C:\\Users\\Ana\\")).toBe("Ana");
    expect(baseName("/")).toBe("/");
  });

  it("carpeta superior en Linux y Windows", () => {
    expect(parentPath("/home/ana")).toBe("/home");
    expect(parentPath("/home")).toBe("/");
    expect(parentPath("/")).toBeNull();
    expect(parentPath("C:\\Users\\Ana")).toBe("C:\\Users");
    expect(parentPath("C:\\Users")).toBe("C:\\");
    expect(parentPath("C:\\")).toBeNull();
  });

  it("nombres especiales en la barra de direcciones", () => {
    expect(virtualFromInput(" Este equipo ")).toBe(THIS_PC);
    expect(virtualFromInput("inicio")).toBe(HOME);
    expect(virtualFromInput("/home")).toBeNull();
  });
});

describe("comprimidos", () => {
  it("ubicaciones de ida y vuelta, incluso con :: en carpetas previas", () => {
    expect(parseArchiveLocation(archiveRoot("/home/a::b/fotos.zip", "2024/enero"))).toEqual({
      archive: "/home/a::b/fotos.zip",
      inner: "2024/enero",
    });
    expect(parseArchiveLocation("/home/fotos.zip")).toBeNull();
  });

  it("subir dentro del comprimido y salir de él", () => {
    expect(parentLocation(archiveRoot("/d/x.rar", "a/b"))).toBe(archiveRoot("/d/x.rar", "a"));
    expect(parentLocation(archiveRoot("/d/x.rar", "a"))).toBe(archiveRoot("/d/x.rar", ""));
    expect(parentLocation(archiveRoot("/d/x.rar", ""))).toBe("/d");
  });

  it("ruta legible y rutas escritas a mano", () => {
    expect(displayPath(archiveRoot("C:\\datos\\x.zip", "a/b"))).toBe("C:\\datos\\x.zip\\a\\b");
    expect(splitArchivePath("/d/fotos.ZIP/2024/../enero")).toEqual({ archive: "/d/fotos.ZIP", inner: "2024/enero" });
    expect(splitArchivePath("/d/notas.txt")).toBeNull();
  });

  it("solo ZIP y RAR reales se abren como carpeta", () => {
    expect(isArchiveFile({ isDir: false, extension: "rar", path: "/d/x.rar" })).toBe(true);
    expect(isArchiveFile({ isDir: true, extension: null, path: "/d/x.rar" })).toBe(false);
    expect(isArchiveFile({ isDir: false, extension: "zip", path: archiveRoot("/d/y.zip", "z.zip") })).toBe(false);
  });
});

describe("Ctrl + rueda", () => {
  it("recorre muchos más tamaños que el menú, de Detalles al más grande", () => {
    let view = { viewMode: "details" as const, iconSize: 96 } as Parameters<typeof stepView>[0];
    const seen: number[] = [];
    for (let i = 0; i < 30; i++) {
      view = stepView(view, true);
      if (seen[seen.length - 1] !== view.iconSize) seen.push(view.iconSize);
    }
    expect(seen).toEqual([...ICON_STEPS]);
    expect(seen.length).toBeGreaterThan(3);
    expect(view).toEqual({ viewMode: "xlarge", iconSize: 256 }); // arriba del todo se queda
  });

  it("hacia abajo encoge y, por debajo del más pequeño, vuelve a Detalles", () => {
    expect(stepView({ viewMode: "large", iconSize: 96 }, false)).toEqual({ viewMode: "large", iconSize: 80 });
    expect(stepView({ viewMode: "medium", iconSize: 32 }, false)).toEqual({ viewMode: "details", iconSize: 32 });
    expect(stepView({ viewMode: "details", iconSize: 32 }, false)).toEqual({ viewMode: "details", iconSize: 32 });
    // Un tamaño fuera de la lista va al siguiente de la lista.
    expect(stepView({ viewMode: "large", iconSize: 100 }, true).iconSize).toBe(112);
  });

  it("el menú Ver sigue teniendo solo sus tres tamaños y marca el más cercano", () => {
    expect(viewFromMenu({ viewMode: "large", iconSize: 144 }, "medium")).toEqual({ viewMode: "medium", iconSize: ICON_SIZES.medium });
    expect(viewFromMenu({ viewMode: "large", iconSize: 144 }, "details")).toEqual({ viewMode: "details", iconSize: 144 });
    expect(modeForSize(40)).toBe("medium");
    expect(modeForSize(112)).toBe("large");
    expect(modeForSize(224)).toBe("xlarge");
  });
});
