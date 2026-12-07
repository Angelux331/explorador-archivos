//! Propiedades de uno o varios elementos: tamaño (recorriendo carpetas),
//! número de archivos y carpetas, fechas, atributos y permisos.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

use crate::{
    archive::{self, ArchiveCache},
    error::AppError,
};

/// Recorrer carpetas enormes no debe dejar el diálogo esperando para siempre.
const TIME_BUDGET: Duration = Duration::from_secs(4);

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Properties {
    pub items: usize,
    pub files: u64,
    pub folders: u64,
    pub total_bytes: u64,
    /// false si se agotó el tiempo y las cifras son un mínimo.
    pub complete: bool,
    /// Carpeta que contiene la selección.
    pub location: Option<String>,
    /// Detalles cuando se eligió un único elemento.
    pub single: Option<ItemDetails>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetails {
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub link_target: Option<String>,
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    pub readonly: bool,
    pub hidden: bool,
    /// Permisos Unix como «rw-r--r-- (644)».
    pub permissions: Option<String>,
    pub owner: Option<String>,
    pub group: Option<String>,
    /// Dentro de un archivo comprimido (solo lectura).
    pub in_archive: bool,
}

fn millis(time: std::io::Result<SystemTime>) -> Option<i64> {
    let time = time.ok()?;
    time.duration_since(UNIX_EPOCH).ok().and_then(|d| i64::try_from(d.as_millis()).ok())
}

struct Totals {
    files: u64,
    folders: u64,
    bytes: u64,
    complete: bool,
    deadline: Instant,
}

fn walk(path: &Path, totals: &mut Totals) {
    if Instant::now() > totals.deadline {
        totals.complete = false;
        return;
    }
    let Ok(meta) = fs::symlink_metadata(path) else { return };
    if meta.is_dir() {
        totals.folders += 1;
        if let Ok(read) = fs::read_dir(path) {
            for entry in read.flatten() {
                walk(&entry.path(), totals);
                if !totals.complete {
                    return;
                }
            }
        }
    } else {
        totals.files += 1;
        totals.bytes += meta.len();
    }
}

#[cfg(unix)]
fn unix_details(meta: &fs::Metadata, details: &mut ItemDetails) {
    use std::os::unix::fs::MetadataExt;
    let mode = meta.mode();
    let bits = ['r', 'w', 'x'];
    let text: String = (0..9).map(|i| if mode & (0o400 >> i) != 0 { bits[i % 3] } else { '-' }).collect();
    details.permissions = Some(format!("{text} ({:o})", mode & 0o777));
    details.owner = lookup("/etc/passwd", meta.uid());
    details.group = lookup("/etc/group", meta.gid());
}

/// Nombre de un usuario o grupo a partir de su número (formato de /etc/passwd y /etc/group).
#[cfg(unix)]
fn lookup(file: &str, id: u32) -> Option<String> {
    let text = fs::read_to_string(file).ok()?;
    text.lines().find_map(|line| {
        let mut fields = line.split(':');
        let name = fields.next()?;
        let number = fields.nth(1)?.parse::<u32>().ok()?;
        (number == id).then(|| name.to_string())
    })
    .or_else(|| Some(id.to_string()))
}

#[cfg(not(unix))]
fn unix_details(_meta: &fs::Metadata, _details: &mut ItemDetails) {}

fn hidden(path: &Path, meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let _ = path;
        meta.file_attributes() & 0x2 != 0
    }
    #[cfg(not(windows))]
    {
        let _ = meta;
        path.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))
    }
}

fn archive_properties(paths: &[String], cache: &ArchiveCache) -> Result<Properties, AppError> {
    let mut props = Properties { items: paths.len(), complete: true, ..Properties::default() };
    for raw in paths {
        let (file, inner) = archive::parse_location(raw)?;
        let entries = cache.entries(&file)?;
        let prefix = format!("{inner}/");
        let exact = entries.iter().find(|e| e.path == inner);
        let is_dir = exact.is_some_and(|e| e.is_dir) || entries.iter().any(|e| e.path.starts_with(&prefix));
        if is_dir {
            props.folders += 1;
            for e in entries.iter().filter(|e| e.path.starts_with(&prefix)) {
                if e.is_dir {
                    props.folders += 1;
                } else {
                    props.files += 1;
                    props.total_bytes += e.size;
                }
            }
        } else if let Some(e) = exact {
            props.files += 1;
            props.total_bytes += e.size;
        }
        props.location = Some(archive::location(&file, inner.rsplit_once('/').map(|(p, _)| p).unwrap_or("")));
        if paths.len() == 1 {
            props.single = Some(ItemDetails {
                name: inner.rsplit('/').next().unwrap_or(&inner).to_string(),
                is_dir,
                modified: exact.and_then(|e| e.modified),
                readonly: true,
                in_archive: true,
                ..ItemDetails::default()
            });
        }
    }
    Ok(props)
}

pub fn properties(paths: &[String], cache: &ArchiveCache) -> Result<Properties, AppError> {
    if paths.is_empty() {
        return Ok(Properties { complete: true, ..Properties::default() });
    }
    if paths.iter().all(|p| p.starts_with(archive::PREFIX)) {
        return archive_properties(paths, cache);
    }
    let mut totals = Totals { files: 0, folders: 0, bytes: 0, complete: true, deadline: Instant::now() + TIME_BUDGET };
    let mut single = None;
    for raw in paths {
        let path = PathBuf::from(raw);
        if !path.is_absolute() {
            return Err(AppError::InvalidPath(raw.clone()));
        }
        let link_meta = fs::symlink_metadata(&path).map_err(|e| AppError::from_io(e, &path))?;
        walk(&path, &mut totals);
        if paths.len() == 1 {
            let meta = fs::metadata(&path).unwrap_or_else(|_| link_meta.clone());
            let mut details = ItemDetails {
                name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| raw.clone()),
                is_dir: meta.is_dir(),
                is_symlink: link_meta.file_type().is_symlink(),
                link_target: fs::read_link(&path).ok().map(|t| t.to_string_lossy().into_owned()),
                created: millis(meta.created()),
                modified: millis(meta.modified()),
                accessed: millis(meta.accessed()),
                readonly: meta.permissions().readonly(),
                hidden: hidden(&path, &meta),
                ..ItemDetails::default()
            };
            unix_details(&meta, &mut details);
            single = Some(details);
        }
    }
    let first = PathBuf::from(&paths[0]);
    Ok(Properties {
        items: paths.len(),
        files: totals.files,
        // Una carpeta elegida no cuenta como «contenida» en sí misma.
        folders: totals.folders.saturating_sub(single.as_ref().map(|d| d.is_dir as u64).unwrap_or(0)),
        total_bytes: totals.bytes,
        complete: totals.complete,
        location: first.parent().map(|p| p.to_string_lossy().into_owned()),
        single,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;

    #[test]
    fn sums_folders_recursively() {
        let tmp = TempDir::new("propiedades");
        fs::create_dir_all(tmp.0.join("a/b")).unwrap();
        fs::write(tmp.0.join("a/uno.txt"), b"12345").unwrap();
        fs::write(tmp.0.join("a/b/dos.txt"), b"123").unwrap();
        let props = properties(&[tmp.0.join("a").to_string_lossy().into()], &ArchiveCache::default()).unwrap();
        assert!(props.complete);
        assert_eq!((props.files, props.folders, props.total_bytes), (2, 1, 8));
        let single = props.single.unwrap();
        assert!(single.is_dir);
        #[cfg(unix)]
        assert!(single.permissions.unwrap().contains('r'));
    }

    #[test]
    fn several_files_add_up() {
        let tmp = TempDir::new("propiedades-varios");
        fs::write(tmp.0.join("x"), b"12").unwrap();
        fs::write(tmp.0.join("y"), b"345").unwrap();
        let paths = [tmp.0.join("x"), tmp.0.join("y")].map(|p| p.to_string_lossy().into_owned());
        let props = properties(&paths, &ArchiveCache::default()).unwrap();
        assert_eq!((props.items, props.files, props.total_bytes), (2, 2, 5));
        assert!(props.single.is_none());
    }
}
