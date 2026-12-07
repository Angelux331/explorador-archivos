//! Integraciones con el escritorio: compartir, fondo de pantalla y qué
//! herramientas de compresión hay instaladas. Cada función comprueba que el
//! sistema la admite; la interfaz solo ofrece lo que `capabilities` declara.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Serialize;

use crate::error::AppError;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareTarget {
    pub id: &'static str,
    pub label: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Compressor {
    /// "zip", "rar", "7z" o "file-roller" (diálogo del gestor de archivadores).
    pub id: &'static str,
    pub label: &'static str,
    pub available: bool,
    /// Por qué no está disponible y cómo habilitarlo.
    pub hint: Option<String>,
}

/// WinRAR (Windows) o las herramientas de RARLAB (Linux: `rar` crea, `unrar` extrae).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WinRar {
    /// Hay algo de RARLAB instalado: se muestra el menú «WinRAR».
    pub installed: bool,
    /// Se pueden crear archivos RAR.
    pub compress: bool,
    pub label: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub winrar: WinRar,
    pub open_with: bool,
    /// «Elegir otra aplicación…» abre el diálogo del sistema (Windows) en vez
    /// de la lista propia de aplicaciones.
    pub native_open_with: bool,
    /// Propiedades ofrece además la ventana del sistema (Windows).
    pub native_properties: bool,
    pub wallpaper: bool,
    pub share_targets: Vec<ShareTarget>,
    pub compressors: Vec<Compressor>,
}

pub fn capabilities() -> Capabilities {
    let compress = find_rar().is_some();
    let extract = compress || find_unrar().is_some();
    Capabilities {
        winrar: WinRar { installed: extract, compress, label: if cfg!(windows) { "WinRAR" } else { "WinRAR (RARLAB)" } },
        open_with: cfg!(any(target_os = "linux", windows)),
        native_open_with: cfg!(windows),
        native_properties: cfg!(windows),
        wallpaper: wallpaper_backend().is_some(),
        share_targets: share_targets(),
        compressors: compressors(),
    }
}

// --- compresores ------------------------------------------------------------

#[cfg(windows)]
fn find_rar() -> Option<PathBuf> {
    ["C:\\Program Files\\WinRAR\\Rar.exe", "C:\\Program Files (x86)\\WinRAR\\Rar.exe"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

#[cfg(not(windows))]
fn find_rar() -> Option<PathBuf> {
    crate::xdg::find_program("rar")
}

#[cfg(windows)]
fn find_unrar() -> Option<PathBuf> {
    ["C:\\Program Files\\WinRAR\\UnRAR.exe", "C:\\Program Files (x86)\\WinRAR\\UnRAR.exe"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

#[cfg(not(windows))]
fn find_unrar() -> Option<PathBuf> {
    crate::xdg::find_program("unrar")
}

fn find_7z() -> Option<PathBuf> {
    #[cfg(windows)]
    if let Some(found) = ["C:\\Program Files\\7-Zip\\7z.exe", "C:\\Program Files (x86)\\7-Zip\\7z.exe"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
    {
        return Some(found);
    }
    ["7z", "7zz", "7za"].iter().find_map(|p| crate::xdg::find_program(p))
}

/// Programa externo que crea ese formato, si está instalado (ZIP no necesita ninguno).
pub fn external_compressor(format: &str) -> Option<PathBuf> {
    match format {
        "rar" => find_rar(),
        "7z" => find_7z(),
        _ => None,
    }
}

/// Gestor de archivadores de GNOME (File Roller): abre su propio diálogo para
/// elegir nombre y formato (tar.xz, 7z, RAR si está «rar», etc.).
pub fn file_roller() -> Option<PathBuf> {
    if cfg!(target_os = "linux") { crate::xdg::find_program("file-roller") } else { None }
}

/// Abre el diálogo «Comprimir» del gestor de archivadores con los elementos elegidos.
pub fn spawn_file_roller(paths: &[String], destination: &str) -> Result<std::process::Child, AppError> {
    let program = file_roller().ok_or_else(|| AppError::Io("El Gestor de archivadores no está instalado.".into()))?;
    Command::new(program)
        .arg("--add")
        .args(paths)
        .current_dir(destination)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AppError::Io(format!("No se pudo abrir el Gestor de archivadores: {e}")))
}

pub fn compressors() -> Vec<Compressor> {
    let rar = find_rar().is_some();
    let seven = find_7z().is_some();
    let mut list = vec![
        Compressor { id: "zip", label: "Archivo ZIP", available: true, hint: None },
        Compressor {
            id: "rar",
            label: "Archivo RAR",
            available: rar,
            hint: (!rar).then(|| {
                if cfg!(windows) {
                    "Requiere WinRAR instalado.".to_string()
                } else {
                    "Requiere el programa «rar» (paquete rar).".to_string()
                }
            }),
        },
        Compressor {
            id: "7z",
            label: "Archivo 7z",
            available: seven,
            hint: (!seven).then(|| {
                if cfg!(windows) {
                    "Requiere 7-Zip instalado.".to_string()
                } else {
                    "Requiere el programa «7z» (paquete 7zip o p7zip-full).".to_string()
                }
            }),
        },
    ];
    if file_roller().is_some() {
        list.push(Compressor {
            id: "file-roller",
            label: "Más formatos (Gestor de archivadores)…",
            available: true,
            hint: None,
        });
    }
    list
}

// --- compartir --------------------------------------------------------------

/// Programas de correo que aceptan adjuntos a través de xdg-email.
const MAIL_CLIENTS: &[&str] = &["thunderbird", "evolution", "geary", "kmail", "claws", "mailspring", "betterbird", "sylpheed"];

#[cfg(target_os = "linux")]
fn share_targets() -> Vec<ShareTarget> {
    let mut targets = Vec::new();
    let mail = crate::apps::default_app_for_mime("x-scheme-handler/mailto").unwrap_or_default().to_lowercase();
    if crate::xdg::find_program("xdg-email").is_some() && MAIL_CLIENTS.iter().any(|c| mail.contains(c)) {
        targets.push(ShareTarget { id: "email", label: "Correo electrónico".into() });
    }
    if crate::xdg::find_program("bluetooth-sendto").is_some() {
        targets.push(ShareTarget { id: "bluetooth", label: "Dispositivo Bluetooth".into() });
    }
    targets
}

/// Windows: la hoja Compartir del sistema (correo, Teléfono, Bluetooth, apps…).
#[cfg(windows)]
fn share_targets() -> Vec<ShareTarget> {
    let _ = MAIL_CLIENTS;
    vec![ShareTarget { id: "windows", label: "Compartir de Windows…".into() }]
}

#[cfg(not(any(target_os = "linux", windows)))]
fn share_targets() -> Vec<ShareTarget> {
    let _ = MAIL_CLIENTS;
    Vec::new()
}

fn spawn_detached(program: &str, args: &[String]) -> Result<(), AppError> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| AppError::Io(format!("No se pudo iniciar «{program}»: {e}")))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub fn share(target: &str, paths: &[PathBuf]) -> Result<(), AppError> {
    if paths.is_empty() {
        return Ok(());
    }
    if let Some(dir) = paths.iter().find(|p| p.is_dir()) {
        return Err(AppError::Io(format!(
            "«{}» es una carpeta. Para compartir carpetas, comprímelas primero.",
            dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        )));
    }
    if !share_targets().iter().any(|t| t.id == target) {
        return Err(AppError::Io("Esa forma de compartir no está disponible en este equipo.".into()));
    }
    let files: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    match target {
        "email" => {
            let args: Vec<String> = files.iter().flat_map(|f| ["--attach".to_string(), f.clone()]).collect();
            spawn_detached("xdg-email", &args)
        }
        "bluetooth" => spawn_detached("bluetooth-sendto", &files),
        // La hoja de Windows necesita la ventana: la abre commands::share_items.
        _ => Err(AppError::Io("Forma de compartir desconocida.".into())),
    }
}

// --- fondo de pantalla ------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WallpaperBackend {
    Gnome,
    Cinnamon,
    Mate,
    Plasma,
    #[cfg_attr(not(windows), allow(dead_code))]
    Windows,
}

fn wallpaper_backend() -> Option<WallpaperBackend> {
    if cfg!(windows) {
        return Some(WallpaperBackend::Windows);
    }
    if !cfg!(target_os = "linux") {
        return None;
    }
    let desktops = crate::xdg::current_desktops();
    let has = |name: &str| desktops.iter().any(|d| d == name);
    let gsettings = crate::xdg::find_program("gsettings").is_some();
    if gsettings && (has("gnome") || has("ubuntu") || has("unity") || has("budgie") || has("pantheon")) {
        Some(WallpaperBackend::Gnome)
    } else if gsettings && (has("x-cinnamon") || has("cinnamon")) {
        Some(WallpaperBackend::Cinnamon)
    } else if gsettings && has("mate") {
        Some(WallpaperBackend::Mate)
    } else if has("kde") && crate::xdg::find_program("plasma-apply-wallpaperimage").is_some() {
        Some(WallpaperBackend::Plasma)
    } else {
        None
    }
}

fn run(program: &str, args: &[&str]) -> Result<(), AppError> {
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| AppError::Io(format!("No se pudo ejecutar «{program}»: {e}")))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(AppError::Io(format!(
            "«{program}» no pudo cambiar el fondo: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )))
    }
}

/// Copia la imagen a ~/.local/share/backgrounds (como Nautilus) para que el
/// fondo no desaparezca si el original se mueve o se borra, y la aplica.
pub fn set_wallpaper(image: &Path) -> Result<(), AppError> {
    let backend = wallpaper_backend()
        .ok_or_else(|| AppError::Io("Cambiar el fondo de pantalla no está disponible en este escritorio.".into()))?;
    fs::metadata(image).map_err(|e| AppError::from_io(e, image))?;
    let data = dirs::data_dir().ok_or_else(|| AppError::Io("No se encuentra la carpeta de datos del usuario.".into()))?;
    let folder = if backend == WallpaperBackend::Windows {
        data.join("Explorador de archivos").join("Fondos")
    } else {
        data.join("backgrounds")
    };
    fs::create_dir_all(&folder).map_err(|e| AppError::from_io(e, &folder))?;
    let name = image.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "fondo".into());
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut copy = folder.join(format!("{stamp}-{name}"));
    // Windows solo admite JPEG, PNG y BMP como fondo: lo demás (WebP) se convierte a PNG.
    let native = image
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "jpg" | "jpeg" | "png" | "bmp"));
    if backend == WallpaperBackend::Windows && !native {
        copy.set_extension("png");
        image::open(image)
            .and_then(|img| img.save_with_format(&copy, image::ImageFormat::Png))
            .map_err(|e| AppError::Io(format!("No se pudo preparar la imagen: {e}")))?;
    } else {
        fs::copy(image, &copy).map_err(|e| AppError::from_io(e, &copy))?;
    }
    let path = copy.to_string_lossy().into_owned();
    let uri = url::Url::from_file_path(&copy).map(|u| u.to_string()).unwrap_or_else(|_| format!("file://{path}"));

    match backend {
        WallpaperBackend::Gnome => {
            run("gsettings", &["set", "org.gnome.desktop.background", "picture-uri", &uri])?;
            // GNOME 42+ usa una clave distinta para el tema oscuro; en versiones antiguas no existe.
            let _ = run("gsettings", &["set", "org.gnome.desktop.background", "picture-uri-dark", &uri]);
            Ok(())
        }
        WallpaperBackend::Cinnamon => run("gsettings", &["set", "org.cinnamon.desktop.background", "picture-uri", &uri]),
        WallpaperBackend::Mate => run("gsettings", &["set", "org.mate.background", "picture-filename", &path]),
        WallpaperBackend::Plasma => run("plasma-apply-wallpaperimage", &[&path]),
        #[cfg(windows)]
        WallpaperBackend::Windows => crate::win::set_wallpaper(&copy),
        #[cfg(not(windows))]
        WallpaperBackend::Windows => unreachable!("solo se elige en Windows"),
    }
}

// --- color de acento ------------------------------------------------------------

/// Color de acento del sistema como "#rrggbb": el de Windows (DWM) o el del
/// escritorio de Linux (KDE `kdeglobals`, GNOME `accent-color`). None si no hay
/// ninguno o no se puede leer; la interfaz usa entonces el verde de Boreal.
pub fn accent_color() -> Option<String> {
    accent_color_impl()
}

#[cfg(windows)]
fn accent_color_impl() -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = Command::new("reg")
        .args(["query", r"HKCU\Software\Microsoft\Windows\DWM", "/v", "AccentColor"])
        .stdin(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let hex = text.split_whitespace().find(|w| w.starts_with("0x"))?;
    let v = u32::from_str_radix(&hex[2..], 16).ok()?;
    // DWM lo guarda como 0xAABBGGRR.
    Some(format!("#{:02x}{:02x}{:02x}", v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff))
}

#[cfg(target_os = "linux")]
fn accent_color_impl() -> Option<String> {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
    if desktop.contains("kde") {
        kde_accent().or_else(gnome_accent)
    } else {
        gnome_accent().or_else(kde_accent)
    }
}

/// KDE: `AccentColor=r,g,b` en la sección [General] de ~/.config/kdeglobals.
#[cfg(target_os = "linux")]
fn kde_accent() -> Option<String> {
    let text = fs::read_to_string(dirs::config_dir()?.join("kdeglobals")).ok()?;
    let mut in_general = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_general = line == "[General]";
            continue;
        }
        if !in_general {
            continue;
        }
        if let Some(value) = line.strip_prefix("AccentColor=") {
            let parts: Vec<u8> = value.split(',').filter_map(|p| p.trim().parse().ok()).collect();
            if parts.len() >= 3 {
                return Some(format!("#{:02x}{:02x}{:02x}", parts[0], parts[1], parts[2]));
            }
            if let Some(h) = value.trim().strip_prefix('#') {
                if h.len() >= 6 {
                    return Some(format!("#{}", h[h.len() - 6..].to_lowercase()));
                }
            }
        }
    }
    None
}

/// GNOME 47+: `accent-color` es un nombre de su paleta (blue, teal, green…).
#[cfg(target_os = "linux")]
fn gnome_accent() -> Option<String> {
    let program = crate::xdg::find_program("gsettings")?;
    let out = Command::new(program)
        .args(["get", "org.gnome.desktop.interface", "accent-color"])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let hex = match raw.trim().trim_matches('\'') {
        "blue" => "#3584e4",
        "teal" => "#2190a4",
        "green" => "#3a944a",
        "yellow" => "#c88800",
        "orange" => "#ed5b00",
        "red" => "#e62d42",
        "pink" => "#d56199",
        "purple" => "#9141ac",
        "slate" => "#6f8396",
        _ => return None,
    };
    Some(hex.to_string())
}

#[cfg(not(any(windows, target_os = "linux")))]
fn accent_color_impl() -> Option<String> {
    None
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zip_is_always_available() {
        let list = compressors();
        assert!(list.iter().any(|c| c.id == "zip" && c.available));
        for missing in list.iter().filter(|c| !c.available) {
            assert!(missing.hint.is_some(), "{} sin explicación", missing.id);
        }
    }

    #[test]
    fn folders_cannot_be_shared() {
        let err = share("bluetooth", &[std::env::temp_dir()]).unwrap_err();
        assert!(err.to_string().contains("carpeta"));
    }
}
