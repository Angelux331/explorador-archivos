use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde::Serialize;
use sysinfo::{DiskKind, Disks};

use crate::error::AppError;

/// Carpeta del usuario con un identificador estable. El frontend pone el nombre
/// visible según el `id`, igual que Windows muestra «Descargas» aunque en disco
/// se llame `Downloads`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownFolder {
    pub id: &'static str,
    pub path: String,
    /// Nombre de la carpeta en disco (en Linux suele venir ya traducido).
    pub folder_name: String,
}

pub fn known_folders() -> Vec<KnownFolder> {
    let candidates: [(&'static str, fn() -> Option<PathBuf>); 7] = [
        ("home", dirs::home_dir),
        ("desktop", dirs::desktop_dir),
        ("downloads", dirs::download_dir),
        ("documents", dirs::document_dir),
        ("pictures", dirs::picture_dir),
        ("music", dirs::audio_dir),
        ("videos", dirs::video_dir),
    ];

    let mut seen = HashSet::new();
    candidates
        .into_iter()
        .filter_map(|(id, locate)| locate().map(|path| (id, path)))
        // xdg-user-dirs apunta a $HOME las carpetas que no existen; no las repetimos.
        .filter(|(_, path)| path.is_dir() && seen.insert(path.clone()))
        .map(|(id, path)| KnownFolder {
            id,
            folder_name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.to_string_lossy().into_owned()),
            path: path.to_string_lossy().into_owned(),
        })
        .collect()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    /// Nombre para mostrar: «Disco local (C:)», «Sistema de archivos», «USB».
    pub label: String,
    pub mount_point: String,
    pub file_system: String,
    /// "ssd", "hdd", "removable" o "unknown".
    pub kind: &'static str,
    pub removable: bool,
    pub read_only: bool,
    pub total_bytes: u64,
    pub available_bytes: u64,
}

pub fn drives() -> Result<Vec<Drive>, AppError> {
    let disks = Disks::new_with_refreshed_list()
        .map_err(|e| AppError::Io(format!("No se pudo leer la lista de unidades: {e}")))?;

    let mut seen = HashSet::new();
    let mut list: Vec<Drive> = disks
        .iter()
        .filter(|disk| {
            let fs = disk.file_system().to_string_lossy();
            is_user_visible(disk.mount_point(), &fs) && seen.insert(disk.mount_point().to_path_buf())
        })
        .map(|disk| {
            let removable = disk.is_removable();
            let kind = if removable {
                "removable"
            } else {
                match disk.kind() {
                    DiskKind::SSD => "ssd",
                    DiskKind::HDD => "hdd",
                    DiskKind::Unknown(_) => "unknown",
                }
            };
            Drive {
                label: drive_label(disk.mount_point(), &disk.name().to_string_lossy(), removable),
                mount_point: disk.mount_point().to_string_lossy().into_owned(),
                file_system: disk.file_system().to_string_lossy().into_owned(),
                kind,
                removable,
                read_only: disk.is_read_only(),
                total_bytes: disk.total_space(),
                available_bytes: disk.available_space(),
            }
        })
        .collect();

    // La raíz del sistema primero; el resto por punto de montaje (C:, D:, …).
    list.sort_by(|a, b| {
        let a_root = a.mount_point == "/";
        let b_root = b.mount_point == "/";
        b_root.cmp(&a_root).then_with(|| a.mount_point.cmp(&b.mount_point))
    });
    Ok(list)
}

#[cfg(windows)]
fn drive_label(mount: &Path, volume_name: &str, removable: bool) -> String {
    let letter = mount.to_string_lossy().trim_end_matches('\\').to_string();
    let name = if !volume_name.trim().is_empty() {
        volume_name.trim().to_string()
    } else if removable {
        "Unidad USB".to_string()
    } else {
        "Disco local".to_string()
    };
    format!("{name} ({letter})")
}

#[cfg(not(windows))]
fn drive_label(mount: &Path, _device: &str, _removable: bool) -> String {
    if mount == Path::new("/") {
        return "Sistema de archivos".to_string();
    }
    mount
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| mount.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn is_user_visible(_mount: &Path, _fs: &str) -> bool {
    true
}

/// En Linux hay decenas de montajes internos (snaps, tmpfs, /boot/efi…) que
/// un explorador no debe enseñar como unidades.
#[cfg(not(windows))]
fn is_user_visible(mount: &Path, fs: &str) -> bool {
    const INTERNAL_FS: &[&str] = &[
        "squashfs", "tmpfs", "devtmpfs", "overlay", "efivarfs", "proc", "sysfs", "cgroup",
        "cgroup2", "autofs", "ramfs", "nsfs", "tracefs", "debugfs", "fuse.snapfuse",
    ];
    const INTERNAL_PREFIXES: &[&str] =
        &["/boot", "/snap", "/var/snap", "/var/lib", "/proc", "/sys", "/dev", "/run", "/tmp"];

    if INTERNAL_FS.contains(&fs) {
        return false;
    }
    if mount == Path::new("/") || mount.starts_with("/run/media") {
        return true;
    }
    !INTERNAL_PREFIXES.iter().any(|prefix| mount.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_folders_exist_and_are_unique() {
        let folders = known_folders();
        assert!(folders.iter().any(|f| f.id == "home"), "siempre debe estar la carpeta personal");
        let mut paths = HashSet::new();
        for folder in &folders {
            assert!(Path::new(&folder.path).is_dir());
            assert!(paths.insert(folder.path.clone()), "ruta repetida: {}", folder.path);
        }
    }

    #[test]
    fn drives_include_a_root() {
        let list = drives().expect("debe poder leer las unidades");
        assert!(!list.is_empty());
        for drive in &list {
            assert!(drive.available_bytes <= drive.total_bytes);
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn internal_mounts_are_hidden() {
        assert!(is_user_visible(Path::new("/"), "ext4"));
        assert!(is_user_visible(Path::new("/media/ana/USB"), "vfat"));
        assert!(is_user_visible(Path::new("/run/media/ana/USB"), "exfat"));
        assert!(!is_user_visible(Path::new("/boot/efi"), "vfat"));
        assert!(!is_user_visible(Path::new("/snap/core/123"), "squashfs"));
        assert!(!is_user_visible(Path::new("/run/user/1000"), "tmpfs"));
    }
}
