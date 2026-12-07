//! Utilidades de freedesktop.org compartidas: carpetas de datos XDG, la línea
//! `Exec` de los archivos `.desktop` y la búsqueda de programas en el PATH.
//! (Solo lo usa Linux; en Windows compila sin uso.)
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::{
    env,
    path::{Path, PathBuf},
};

/// XDG_DATA_HOME seguido de XDG_DATA_DIRS, en orden de prioridad.
pub fn data_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = dirs::data_dir().into_iter().collect();
    let system = env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    for dir in system.split(':').filter(|d| !d.is_empty()).map(PathBuf::from) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Divide la línea Exec respetando comillas dobles, como pide la especificación.
pub fn split_exec(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => quoted = !quoted,
            '\\' if quoted => {
                if let Some(next) = chars.next() {
                    current.push(next);
                }
            }
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    args.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        args.push(current);
    }
    args
}

/// Ruta de un programa por nombre (como `which`), o la propia ruta si es absoluta.
pub fn find_program(program: &str) -> Option<PathBuf> {
    if program.contains('/') {
        return Path::new(program).is_file().then(|| PathBuf::from(program));
    }
    let paths = env::var_os("PATH")?;
    env::split_paths(&paths).map(|dir| dir.join(program)).find(|p| p.is_file())
}

/// Escritorios activos según XDG_CURRENT_DESKTOP («ubuntu:GNOME» → ["ubuntu", "gnome"]).
pub fn current_desktops() -> Vec<String> {
    env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .filter(|d| !d.is_empty())
        .map(|d| d.to_lowercase())
        .collect()
}

/// Lee los pares clave=valor de un grupo de un archivo con formato .desktop.
pub fn read_group<'a>(text: &'a str, group: &str) -> Vec<(&'a str, &'a str)> {
    let header = format!("[{group}]");
    let mut inside = false;
    let mut pairs = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == header;
            continue;
        }
        if inside && !line.starts_with('#') {
            if let Some((key, value)) = line.split_once('=') {
                pairs.push((key.trim(), value.trim()));
            }
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_lines_respect_quotes() {
        assert_eq!(split_exec(r#"/bin/sh -c "echo %u" %o"#), ["/bin/sh", "-c", "echo %u", "%o"]);
        assert_eq!(split_exec("env A=1  app   %F"), ["env", "A=1", "app", "%F"]);
    }

    #[test]
    fn reads_only_the_requested_group() {
        let text = "[Desktop Entry]\nName=Visor\n# comentario\nExec=visor %f\n[Desktop Action nueva]\nName=Otra\n";
        assert_eq!(read_group(text, "Desktop Entry"), [("Name", "Visor"), ("Exec", "visor %f")]);
    }
}
