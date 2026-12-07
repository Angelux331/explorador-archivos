const dateFormat = new Intl.DateTimeFormat("es-ES", {
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  hour: "numeric",
  minute: "2-digit",
});

const integer = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 0 });
const decimal = new Intl.NumberFormat("es-ES", { maximumFractionDigits: 1 });

export function formatDate(ms: number | null): string {
  if (ms === null) return "";
  return dateFormat.format(new Date(ms)).replace(",", "");
}

/** Igual que la columna Tamaño del Explorador: siempre en KB, redondeando hacia arriba. */
export function formatSizeColumn(bytes: number | null): string {
  if (bytes === null) return "";
  if (bytes === 0) return "0 KB";
  return `${integer.format(Math.ceil(bytes / 1024))} KB`;
}

/** Tamaño legible para barras de estado y unidades: «1,5 MB», «931 GB». */
export function formatBytes(bytes: number): string {
  const units = ["bytes", "KB", "MB", "GB", "TB", "PB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const shown = unit === 0 ? integer.format(value) : decimal.format(value);
  return `${shown} ${units[unit]}`;
}

export function pluralize(count: number, singular: string, plural: string): string {
  return `${integer.format(count)} ${count === 1 ? singular : plural}`;
}
