import { HardDrive20Regular, UsbStick20Regular } from "@fluentui/react-icons";
import { formatBytes } from "../lib/format";
import type { Location } from "../lib/locations";
import { usePlaces } from "../state/places";

interface ThisPcViewProps {
  onNavigate: (location: Location) => void;
  onOpenInNewTab: (location: Location) => void;
}

/** Unidades reales con su capacidad, leídas por el backend. */
export function ThisPcView({ onNavigate, onOpenInNewTab }: ThisPcViewProps) {
  const { drives, error } = usePlaces();

  return (
    <div className="page">
      <section className="page-section" aria-labelledby="devices">
        <h2 id="devices" className="page-heading">
          Dispositivos y unidades
        </h2>
        {drives.length === 0 && error ? (
          <p className="page-message">{error}</p>
        ) : (
          <div className="drive-grid">
            {drives.map((drive) => {
              const used = drive.totalBytes - drive.availableBytes;
              const ratio = drive.totalBytes > 0 ? used / drive.totalBytes : 0;
              const percent = Math.round(ratio * 100);
              return (
                <button
                  key={drive.mountPoint}
                  type="button"
                  className="drive-tile"
                  title={`${drive.mountPoint} · ${drive.fileSystem}${drive.readOnly ? " · solo lectura" : ""}`}
                  onDoubleClick={() => onNavigate(drive.mountPoint)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      onNavigate(drive.mountPoint);
                    }
                  }}
                  onMouseDown={(e) => {
                    if (e.button === 1) {
                      e.preventDefault();
                      onOpenInNewTab(drive.mountPoint);
                    }
                  }}
                >
                  <span className="drive-icon" aria-hidden>
                    {drive.removable ? <UsbStick20Regular /> : <HardDrive20Regular />}
                  </span>
                  <span className="drive-text">
                    <span className="drive-name">{drive.label}</span>
                    <span
                      className="drive-meter"
                      role="meter"
                      aria-label={`Espacio usado en ${drive.label}`}
                      aria-valuemin={0}
                      aria-valuemax={100}
                      aria-valuenow={percent}
                    >
                      <span className={`drive-meter-fill${ratio >= 0.9 ? " is-critical" : ""}`} style={{ width: `${percent}%` }} />
                    </span>
                    <span className="drive-sub">
                      {formatBytes(drive.availableBytes)} disponibles de {formatBytes(drive.totalBytes)}
                    </span>
                  </span>
                </button>
              );
            })}
          </div>
        )}
      </section>
    </div>
  );
}
