//! Abrir fotos y vídeos con el Visor de fotos cuando es la aplicación
//! predeterminada, pasándole el orden de la vista (`--sort=clave:dirección`):
//! así el visor recorre la carpeta en el mismo orden que se ve aquí.
//!
//! Si la predeterminada es otra aplicación, `launch` devuelve `false` y el
//! archivo se abre de la forma normal: se respeta lo que el usuario eligió.

use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::error::AppError;

/// Extensiones que el visor puede tener como suyas (las que registra).
const MEDIA: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "gif", "webp", "bmp", "ico", "avif", "tif", "tiff", "heic", "heif", "jxl", "dng", "cr2",
    "cr3", "nef", "arw", "orf", "rw2", "raf", "mp4", "m4v", "webm", "mov", "mkv", "avi", "wmv", "3gp", "mpg", "mpeg", "ogv",
];

fn extension(path: &Path) -> Option<String> {
    path.extension().map(|e| e.to_string_lossy().to_lowercase())
}

/// `--sort=modified:desc`, o None si la vista no dio un orden reconocible.
pub fn sort_arg(key: &str, direction: &str) -> Option<String> {
    let key = match key {
        "name" | "modified" | "size" | "type" => key,
        _ => return None,
    };
    let direction = if direction == "desc" { "desc" } else { "asc" };
    Some(format!("--sort={key}:{direction}"))
}

/// Lanza el visor si es el predeterminado para este archivo. `Ok(false)` = no lo es.
pub fn launch(file: &Path, key: &str, direction: &str) -> Result<bool, AppError> {
    let Some(ext) = extension(file).filter(|e| MEDIA.contains(&e.as_str())) else { return Ok(false) };
    let Some(program) = default_viewer(&ext) else { return Ok(false) };
    let mut command = Command::new(&program);
    if let Some(arg) = sort_arg(key, direction) {
        command.arg(arg);
    }
    command
        .arg(file)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| true)
        .map_err(|e| AppError::Io(format!("No se pudo abrir el Visor de fotos: {e}")))
}

#[cfg(windows)]
fn default_viewer(ext: &str) -> Option<PathBuf> {
    let exe = crate::win::default_executable(&format!(".{ext}"))?;
    let path = PathBuf::from(&exe);
    let name = path.file_name()?.to_string_lossy().to_lowercase();
    (name == "visor-fotos.exe" && path.is_file()).then_some(path)
}

#[cfg(target_os = "linux")]
fn default_viewer(ext: &str) -> Option<PathBuf> {
    const DESKTOP_ID: &str = "visor-fotos.desktop";
    let mime = mime_guess::from_ext(ext).first_raw()?;
    let xdg_mime = crate::xdg::find_program("xdg-mime")?;
    let out = Command::new(xdg_mime).args(["query", "default", mime]).stdin(Stdio::null()).output().ok()?;
    if String::from_utf8_lossy(&out.stdout).trim() != DESKTOP_ID {
        return None;
    }
    // El programa sale de la línea Exec del .desktop que instaló el visor.
    let entry = crate::xdg::data_dirs()
        .into_iter()
        .map(|d| d.join("applications").join(DESKTOP_ID))
        .find(|p| p.is_file())?;
    let text = std::fs::read_to_string(entry).ok()?;
    let exec = crate::xdg::read_group(&text, "Desktop Entry").into_iter().find(|(k, _)| *k == "Exec")?.1;
    let program = crate::xdg::split_exec(exec).into_iter().next()?;
    crate::xdg::find_program(&program)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn default_viewer(_ext: &str) -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_argument_matches_the_viewer() {
        assert_eq!(sort_arg("modified", "desc").as_deref(), Some("--sort=modified:desc"));
        assert_eq!(sort_arg("name", "").as_deref(), Some("--sort=name:asc"));
        assert_eq!(sort_arg("", "asc"), None);
    }

    /// Prueba manual con el visor instalado como predeterminado:
    /// VIEWER_FILE="C:\fotos\a.jpg" cargo test opens_in_the_viewer -- --ignored
    #[test]
    #[ignore]
    fn opens_in_the_viewer() {
        let file = std::env::var("VIEWER_FILE").expect("VIEWER_FILE");
        assert!(launch(Path::new(&file), "modified", "desc").unwrap(), "el visor no es el predeterminado");
    }

    #[test]
    fn other_files_never_go_to_the_viewer() {
        assert!(!launch(Path::new("/no/existe/nota.txt"), "name", "asc").unwrap());
    }
}
