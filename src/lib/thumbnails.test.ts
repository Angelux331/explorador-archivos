import { describe, expect, it, vi } from "vitest";

// thumbnails.ts importa la API de Tauri; aquí solo se prueban las reglas puras.
vi.mock("./api", () => ({ api: {}, assetUrl: (p: string) => p }));

const { hasOwnIcon, mayHaveFolderPreview, mayHaveThumbnail } = await import("./thumbnails");

const file = (path: string, extra: Partial<{ isDir: boolean; size: number }> = {}) => ({
  path,
  isDir: extra.isDir ?? false,
  size: extra.size ?? 1024,
  extension: path.includes(".") ? path.split(".").pop()!.toLowerCase() : null,
});

describe("miniaturas e iconos propios", () => {
  it("los programas, accesos directos y lanzadores llevan su propio icono", () => {
    for (const name of ["C:\\Juegos\\juego.exe", "C:\\x\\Atajo.lnk", "/home/a/app.desktop", "C:\\x\\setup.msi"]) {
      expect(hasOwnIcon(file(name))).toBe(true);
      expect(mayHaveThumbnail(file(name))).toBe(true);
    }
  });

  it("las fotos, vídeos y documentos piden miniatura pero no son iconos propios", () => {
    for (const name of ["/fotos/a.jpg", "/v/b.mp4", "/d/c.pdf", "/d/informe.docx", "/m/cancion.mp3"]) {
      expect(mayHaveThumbnail(file(name))).toBe(true);
      expect(hasOwnIcon(file(name))).toBe(false);
    }
  });

  it("las carpetas muestran su contenido desde los iconos medianos, salvo dentro de un comprimido", () => {
    const folder = { isDir: true, path: "C:\\Users\\a\\Fotos" };
    expect(mayHaveFolderPreview(folder, 48)).toBe(true);
    expect(mayHaveFolderPreview(folder, 192)).toBe(true);
    expect(mayHaveFolderPreview(folder, 18)).toBe(false); // Detalles
    expect(mayHaveFolderPreview({ isDir: true, path: "archive:/x/a.zip::fotos" }, 96)).toBe(false);
    expect(mayHaveFolderPreview({ isDir: false, path: "/x/a.png" }, 96)).toBe(false);
  });

  it("carpetas, archivos vacíos, tipos sin vista previa y comprimidos por dentro no piden nada", () => {
    expect(mayHaveThumbnail(file("/x/carpeta.exe", { isDir: true }))).toBe(false);
    expect(mayHaveThumbnail(file("/x/vacio.exe", { size: 0 }))).toBe(false);
    expect(mayHaveThumbnail(file("/x/notas.txt"))).toBe(false);
    expect(mayHaveThumbnail(file("archive:/x/a.zip::juego.exe"))).toBe(false);
    expect(hasOwnIcon(file("archive:/x/a.zip::juego.exe"))).toBe(false);
  });
});
