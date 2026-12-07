//! Operaciones inmediatas sobre archivos: crear, renombrar, papelera y borrado
//! definitivo. Copiar y mover, que pueden tardar, viven en `transfer.rs`.

use std::{
    fs::{self, OpenOptions},
    path::{Path, PathBuf},
};

use crate::error::AppError;

/// Comprueba un nombre de archivo o carpeta. Se aplican las reglas de Windows
/// también en Linux para que lo creado aquí se pueda copiar a cualquier unidad.
pub fn validate_name(name: &str) -> Result<(), AppError> {
    let invalid = |why: &str| Err(AppError::InvalidName(format!("El nombre «{name}» no es válido: {why}.")));

    if name.is_empty() || name.trim().is_empty() {
        return Err(AppError::InvalidName("Escribe un nombre.".to_string()));
    }
    if name == "." || name == ".." {
        return invalid("está reservado por el sistema");
    }
    if name.len() > 255 {
        return invalid("es demasiado largo (máximo 255 bytes)");
    }
    if let Some(c) = name.chars().find(|c| matches!(c, '/' | '\\' | '<' | '>' | ':' | '"' | '|' | '?' | '*') || c.is_control()) {
        let shown = if c.is_control() { "un carácter de control".to_string() } else { format!("«{c}»") };
        return invalid(&format!("no puede contener {shown}"));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return invalid("no puede terminar en punto ni en espacio");
    }
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if reserved {
        return invalid("Windows reserva ese nombre para dispositivos");
    }
    Ok(())
}

fn ensure_dir(path: &Path) -> Result<(), AppError> {
    if !path.is_absolute() {
        return Err(AppError::InvalidPath(path.display().to_string()));
    }
    let meta = fs::metadata(path).map_err(|e| AppError::from_io(e, path))?;
    if !meta.is_dir() {
        return Err(AppError::NotADirectory(path.display().to_string()));
    }
    Ok(())
}

/// «Nueva carpeta», «Nueva carpeta (2)», «Nueva carpeta (3)»…
pub fn unique_child(parent: &Path, stem: &str, extension: Option<&str>) -> PathBuf {
    let make = |n: u32| {
        let base = if n == 1 { stem.to_string() } else { format!("{stem} ({n})") };
        match extension {
            Some(ext) => parent.join(format!("{base}.{ext}")),
            None => parent.join(base),
        }
    };
    (1..).map(make).find(|p| fs::symlink_metadata(p).is_err()).expect("hay infinitos candidatos")
}

fn display(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn create_folder(parent: &Path, name: Option<&str>) -> Result<String, AppError> {
    ensure_dir(parent)?;
    let target = match name {
        Some(n) => {
            validate_name(n)?;
            parent.join(n)
        }
        None => unique_child(parent, "Nueva carpeta", None),
    };
    fs::create_dir(&target).map_err(|e| AppError::from_io(e, &target))?;
    Ok(display(&target))
}

pub fn create_text_file(parent: &Path, name: Option<&str>) -> Result<String, AppError> {
    ensure_dir(parent)?;
    let target = match name {
        Some(n) => {
            validate_name(n)?;
            parent.join(n)
        }
        None => unique_child(parent, "Nuevo documento de texto", Some("txt")),
    };
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| AppError::from_io(e, &target))?;
    Ok(display(&target))
}

/// ¿Apuntan las dos rutas al mismo archivo? Cubre el cambio solo de mayúsculas
/// en sistemas de archivos que no distinguen entre ellas.
fn same_file(a: &Path, b: &Path) -> bool {
    match (dunce::canonicalize(a), dunce::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

pub fn rename(path: &Path, new_name: &str) -> Result<String, AppError> {
    validate_name(new_name)?;
    fs::symlink_metadata(path).map_err(|e| AppError::from_io(e, path))?;
    let parent = path.parent().ok_or_else(|| AppError::InvalidPath(path.display().to_string()))?;
    let target = parent.join(new_name);
    if target == path {
        return Ok(display(path));
    }
    // fs::rename sobrescribe archivos en silencio; aquí nunca se pisa nada.
    if fs::symlink_metadata(&target).is_ok() && !same_file(path, &target) {
        return Err(AppError::AlreadyExists(new_name.to_string()));
    }
    fs::rename(path, &target).map_err(|e| AppError::from_io(e, path))?;
    Ok(display(&target))
}

/// Rutas absolutas, existentes y que no sean raíces de unidad.
fn checked_targets(paths: &[String]) -> Result<Vec<PathBuf>, AppError> {
    paths
        .iter()
        .map(|raw| {
            let path = PathBuf::from(raw);
            if !path.is_absolute() || path.parent().is_none() {
                return Err(AppError::InvalidPath(raw.clone()));
            }
            fs::symlink_metadata(&path).map_err(|e| AppError::from_io(e, &path))?;
            Ok(path)
        })
        .collect()
}

pub fn move_to_trash(paths: &[String]) -> Result<(), AppError> {
    let targets = checked_targets(paths)?;
    trash::delete_all(&targets).map_err(|err| match err {
        #[cfg(all(unix, not(target_os = "macos")))]
        trash::Error::FileSystem { path, source } => AppError::from_io(source, &path),
        trash::Error::Os { description, .. } | trash::Error::Unknown { description } => AppError::Io(format!(
            "No se pudo enviar a la papelera: {description}. Puedes eliminarlo de forma permanente con Mayús+Supr."
        )),
        other => AppError::Io(format!("No se pudo enviar a la papelera ({other:?}).")),
    })
}

pub fn delete_permanently(paths: &[String]) -> Result<(), AppError> {
    for path in checked_targets(paths)? {
        let meta = fs::symlink_metadata(&path).map_err(|e| AppError::from_io(e, &path))?;
        let result = if meta.is_dir() { fs::remove_dir_all(&path) } else { fs::remove_file(&path) };
        result.map_err(|e| AppError::from_io(e, &path))?;
    }
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new(tag: &str) -> Self {
            let unique = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
            let dir = std::env::temp_dir().join(format!("explorador-ops-{tag}-{unique}"));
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
    fn names_follow_windows_rules() {
        assert!(validate_name("informe final.pdf").is_ok());
        assert!(validate_name(".bashrc").is_ok());
        assert!(validate_name("COM10").is_ok());
        for bad in ["", "   ", ".", "..", "a/b", "a:b", "que?", "fin.", "fin ", "CON", "nul.txt", "com1", "LPT9.log"] {
            assert!(validate_name(bad).is_err(), "debería rechazar «{bad}»");
        }
    }

    #[test]
    fn new_folder_gets_a_free_name() {
        let tmp = TempDir::new("nueva");
        let first = create_folder(&tmp.0, None).unwrap();
        let second = create_folder(&tmp.0, None).unwrap();
        assert!(first.ends_with("Nueva carpeta"));
        assert!(second.ends_with("Nueva carpeta (2)"));
        let file = create_text_file(&tmp.0, None).unwrap();
        assert!(file.ends_with("Nuevo documento de texto.txt"));
    }

    #[test]
    fn create_refuses_existing_names() {
        let tmp = TempDir::new("existe");
        create_folder(&tmp.0, Some("Fotos")).unwrap();
        assert!(matches!(create_folder(&tmp.0, Some("Fotos")), Err(AppError::AlreadyExists(_))));
        assert!(matches!(create_text_file(&tmp.0, Some("Fotos")), Err(AppError::AlreadyExists(_))));
    }

    #[test]
    fn rename_never_overwrites() {
        let tmp = TempDir::new("renombrar");
        fs::write(tmp.0.join("a.txt"), b"a").unwrap();
        fs::write(tmp.0.join("b.txt"), b"b").unwrap();
        let err = rename(&tmp.0.join("a.txt"), "b.txt").unwrap_err();
        assert!(matches!(err, AppError::AlreadyExists(_)));
        assert_eq!(fs::read(tmp.0.join("b.txt")).unwrap(), b"b");

        let renamed = rename(&tmp.0.join("a.txt"), "c.txt").unwrap();
        assert!(renamed.ends_with("c.txt"));
        assert!(!tmp.0.join("a.txt").exists());
    }

    #[test]
    fn permanent_delete_removes_files_and_trees() {
        let tmp = TempDir::new("borrar");
        fs::create_dir_all(tmp.0.join("dir/sub")).unwrap();
        fs::write(tmp.0.join("dir/sub/x.txt"), b"x").unwrap();
        fs::write(tmp.0.join("y.txt"), b"y").unwrap();
        let targets = [tmp.0.join("dir"), tmp.0.join("y.txt")].map(|p| p.to_string_lossy().into_owned());
        delete_permanently(&targets).unwrap();
        assert_eq!(fs::read_dir(&tmp.0).unwrap().count(), 0);
    }

    #[test]
    fn roots_and_relative_paths_are_refused() {
        assert!(matches!(delete_permanently(&["/".to_string()]), Err(AppError::InvalidPath(_))));
        assert!(matches!(move_to_trash(&["relativa".to_string()]), Err(AppError::InvalidPath(_))));
    }
}
