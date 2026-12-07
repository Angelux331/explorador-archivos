use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::AppError;

/// Un tramo de la barra de direcciones: nombre visible y ruta a la que navega.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PathSegment {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedPath {
    pub path: String,
    pub is_dir: bool,
}

/// Divide una ruta absoluta en tramos, de la raíz hacia la carpeta actual.
/// La raíz se nombra `C:` en Windows y `/` en Linux; el frontend la sustituye
/// por la etiqueta de la unidad cuando la conoce.
pub fn segments(path: &Path) -> Vec<PathSegment> {
    let mut list: Vec<PathSegment> = path
        .ancestors()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| PathSegment {
            name: segment_name(p),
            path: p.to_string_lossy().into_owned(),
        })
        .collect();
    list.reverse();
    list
}

fn segment_name(path: &Path) -> String {
    match path.file_name() {
        Some(name) => name.to_string_lossy().into_owned(),
        None => {
            let raw = path.to_string_lossy();
            let trimmed = raw.trim_end_matches(['\\', '/']);
            if trimmed.is_empty() { raw.into_owned() } else { trimmed.to_string() }
        }
    }
}

/// Interpreta lo que el usuario escribe en la barra de direcciones:
/// quita comillas, expande `~` y comprueba que la ruta existe.
pub fn resolve(input: &str) -> Result<ResolvedPath, AppError> {
    let trimmed = input.trim().trim_matches('"').trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidPath(input.to_string()));
    }
    let expanded = expand_home(trimmed);
    if !expanded.is_absolute() {
        return Err(AppError::InvalidPath(trimmed.to_string()));
    }
    let canonical = dunce::canonicalize(&expanded).map_err(|e| AppError::from_io(e, &expanded))?;
    Ok(ResolvedPath {
        is_dir: canonical.is_dir(),
        path: canonical.to_string_lossy().into_owned(),
    })
}

fn expand_home(input: &str) -> PathBuf {
    let Some(home) = dirs::home_dir() else {
        return PathBuf::from(input);
    };
    if input == "~" {
        return home;
    }
    match input.strip_prefix("~/").or_else(|| input.strip_prefix("~\\")) {
        Some(rest) => home.join(rest),
        None => PathBuf::from(input),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn segments_from_root_to_leaf() {
        let got = segments(Path::new("/home/ana/Descargas"));
        let names: Vec<&str> = got.iter().map(|s| s.name.as_str()).collect();
        let paths: Vec<&str> = got.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(names, ["/", "home", "ana", "Descargas"]);
        assert_eq!(paths, ["/", "/home", "/home/ana", "/home/ana/Descargas"]);
    }

    #[cfg(windows)]
    #[test]
    fn segments_from_drive_to_leaf() {
        let got = segments(Path::new(r"C:\Users\Ana"));
        let names: Vec<&str> = got.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["C:", "Users", "Ana"]);
    }

    #[test]
    fn resolve_rejects_relative_and_empty() {
        assert!(matches!(resolve("   "), Err(AppError::InvalidPath(_))));
        assert!(matches!(resolve("carpeta/relativa"), Err(AppError::InvalidPath(_))));
    }

    #[test]
    fn resolve_expands_home() {
        let home = dirs::home_dir().expect("el entorno de pruebas necesita HOME");
        let got = resolve("~").expect("~ debe resolverse");
        assert!(got.is_dir);
        assert_eq!(PathBuf::from(got.path), dunce::canonicalize(home).unwrap());
    }
}
