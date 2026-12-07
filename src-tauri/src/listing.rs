use std::{
    fs::{self, Metadata},
    io,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

use crate::{
    error::AppError,
    paths::{self, PathSegment},
};

/// Un archivo o carpeta tal como lo devuelve el sistema de archivos.
/// Las fechas van en milisegundos desde 1970; `None` si el sistema no las guarda
/// (la fecha de creación no existe en todos los sistemas de archivos de Linux).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    /// Tamaño en bytes; solo para archivos.
    pub size: Option<u64>,
    pub modified: Option<i64>,
    pub created: Option<i64>,
    pub accessed: Option<i64>,
    /// Extensión en minúsculas, sin punto; solo para archivos.
    pub extension: Option<String>,
    pub hidden: bool,
    pub readonly: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DirListing {
    pub path: String,
    pub parent: Option<String>,
    pub segments: Vec<PathSegment>,
    pub entries: Vec<Entry>,
    /// Elementos que el sistema enumeró pero no dejó leer.
    pub unreadable: u32,
}

pub fn list_dir(path: &Path) -> Result<DirListing, AppError> {
    if !path.is_absolute() {
        return Err(AppError::InvalidPath(path.display().to_string()));
    }
    let meta = fs::metadata(path).map_err(|e| AppError::from_io(e, path))?;
    if !meta.is_dir() {
        return Err(AppError::NotADirectory(path.display().to_string()));
    }

    let reader = fs::read_dir(path).map_err(|e| AppError::from_io(e, path))?;
    let mut entries = Vec::new();
    let mut unreadable = 0;
    for item in reader {
        match item {
            Ok(item) => entries.push(build_entry(&item)),
            Err(_) => unreadable += 1,
        }
    }

    Ok(DirListing {
        path: path.to_string_lossy().into_owned(),
        parent: path.parent().map(|p| p.to_string_lossy().into_owned()),
        segments: paths::segments(path),
        entries,
        unreadable,
    })
}

// Los nombres que no son UTF-8 válido (posibles en Linux) se convierten con
// pérdida; abrir esos elementos queda pendiente de una representación en bytes.
fn build_entry(item: &fs::DirEntry) -> Entry {
    let path = item.path();
    let name = item.file_name().to_string_lossy().into_owned();

    // `DirEntry::metadata` no sigue enlaces simbólicos. Para un enlace mostramos
    // los datos del destino y, si el destino no existe, los del propio enlace.
    let link_meta = item.metadata().ok();
    let is_symlink = link_meta.as_ref().is_some_and(|m| m.file_type().is_symlink());
    let meta = if is_symlink { fs::metadata(&path).ok().or(link_meta) } else { link_meta };

    let is_dir = meta.as_ref().is_some_and(Metadata::is_dir);
    let extension = if is_dir {
        None
    } else {
        path.extension().map(|e| e.to_string_lossy().to_lowercase())
    };

    Entry {
        hidden: is_hidden(&name, meta.as_ref()),
        readonly: meta.as_ref().is_some_and(|m| m.permissions().readonly()),
        size: meta.as_ref().filter(|m| !m.is_dir()).map(Metadata::len),
        modified: meta.as_ref().and_then(|m| to_millis(m.modified())),
        created: meta.as_ref().and_then(|m| to_millis(m.created())),
        accessed: meta.as_ref().and_then(|m| to_millis(m.accessed())),
        path: path.to_string_lossy().into_owned(),
        name,
        is_dir,
        is_symlink,
        extension,
    }
}

#[cfg(windows)]
pub fn is_hidden(_name: &str, meta: Option<&Metadata>) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    meta.is_some_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

#[cfg(not(windows))]
pub fn is_hidden(name: &str, _meta: Option<&Metadata>) -> bool {
    name.starts_with('.')
}

fn to_millis(time: io::Result<SystemTime>) -> Option<i64> {
    let time = time.ok()?;
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_millis()).ok(),
        Err(before) => i64::try_from(before.duration().as_millis()).ok().map(|ms| -ms),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let dir = std::env::temp_dir().join(format!("explorador-test-{tag}-{unique}"));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn lists_files_and_folders_with_metadata() {
        let tmp = TempDir::new("listado");
        fs::write(tmp.0.join("Informe.PDF"), b"12345").unwrap();
        fs::create_dir(tmp.0.join("fotos.2024")).unwrap();

        let listing = list_dir(&tmp.0).unwrap();
        assert_eq!(listing.entries.len(), 2);
        assert_eq!(listing.unreadable, 0);

        let file = listing.entries.iter().find(|e| e.name == "Informe.PDF").unwrap();
        assert!(!file.is_dir);
        assert_eq!(file.size, Some(5));
        assert_eq!(file.extension.as_deref(), Some("pdf"));
        assert!(file.modified.is_some());

        let folder = listing.entries.iter().find(|e| e.name == "fotos.2024").unwrap();
        assert!(folder.is_dir);
        assert_eq!(folder.size, None);
        assert_eq!(folder.extension, None, "una carpeta con punto no tiene extensión");
    }

    #[test]
    fn missing_folder_is_not_found() {
        let tmp = TempDir::new("inexistente");
        let err = list_dir(&tmp.0.join("no-existe")).unwrap_err();
        assert!(matches!(err, AppError::NotFound(_)));
    }

    #[test]
    fn file_is_not_a_directory() {
        let tmp = TempDir::new("archivo");
        let file = tmp.0.join("nota.txt");
        fs::write(&file, b"hola").unwrap();
        assert!(matches!(list_dir(&file).unwrap_err(), AppError::NotADirectory(_)));
    }

    #[test]
    fn relative_path_is_rejected() {
        assert!(matches!(list_dir(Path::new("relativa")).unwrap_err(), AppError::InvalidPath(_)));
    }

    #[cfg(unix)]
    #[test]
    fn dotfiles_are_hidden_and_broken_links_still_listed() {
        let tmp = TempDir::new("ocultos");
        fs::write(tmp.0.join(".oculto"), b"").unwrap();
        std::os::unix::fs::symlink(tmp.0.join("no-existe"), tmp.0.join("enlace-roto")).unwrap();

        let listing = list_dir(&tmp.0).unwrap();
        let hidden = listing.entries.iter().find(|e| e.name == ".oculto").unwrap();
        assert!(hidden.hidden);
        let link = listing.entries.iter().find(|e| e.name == "enlace-roto").unwrap();
        assert!(link.is_symlink);
        assert!(!link.is_dir);
    }
}
