//! «Abrir con»: aplicaciones instaladas capaces de abrir los archivos elegidos.
//!
//! Linux: se leen los `.desktop` de las carpetas `applications` de XDG (como
//! GNOME), los tipos MIME con sus «padres» de shared-mime-info y las
//! preferencias de `mimeapps.list` para saber cuál es la predeterminada.
//! Windows: las aplicaciones recomendadas del Shell (SHAssocEnumHandlers),
//! como el submenú «Abrir con» del Explorador; «Elegir otra aplicación…» usa
//! el diálogo de Windows (ver `win::open_with_dialog`).

use serde::Serialize;

#[cfg(not(any(target_os = "linux", windows)))]
use {crate::error::AppError, std::path::PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    /// Ruta de un icono que la interfaz puede cargar, si se encontró.
    pub icon: Option<String>,
    pub is_default: bool,
}

#[cfg(windows)]
pub use crate::win::{apps_for, open_with};

/// Windows no deja a los programas fijar la aplicación predeterminada: se hace
/// con la casilla «Usar siempre» del diálogo de Windows.
#[cfg(windows)]
pub fn set_default(_app_id: &str, _sample: &std::path::Path) -> Result<(), crate::error::AppError> {
    Err(crate::error::AppError::Io(
        "En Windows, la aplicación predeterminada se elige en el diálogo «Elegir otra aplicación…».".into(),
    ))
}

/// En Windows la lista completa la muestra el propio diálogo del sistema.
#[cfg(windows)]
pub fn all_apps() -> Result<Vec<AppInfo>, crate::error::AppError> {
    Ok(Vec::new())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn apps_for(_paths: &[PathBuf]) -> Result<Vec<AppInfo>, AppError> {
    Ok(Vec::new())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn open_with(_app_id: &str, _paths: &[PathBuf]) -> Result<(), AppError> {
    Err(AppError::Io("«Abrir con» no está disponible en este sistema.".into()))
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn all_apps() -> Result<Vec<AppInfo>, AppError> {
    Ok(Vec::new())
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn set_default(_app_id: &str, _sample: &std::path::Path) -> Result<(), AppError> {
    Err(AppError::Io("Cambiar la aplicación predeterminada no está disponible en este sistema.".into()))
}

#[cfg(target_os = "linux")]
pub use linux::{all_apps, apps_for, default_app_for_mime, desktop_file_icon, open_with, set_default};

/// «Buscar otra aplicación en el equipo…»: abre los archivos con un programa
/// elegido a mano (un ejecutable, una AppImage o, en Linux, un archivo .desktop).
pub fn open_with_program(program: &std::path::Path, paths: &[std::path::PathBuf]) -> Result<(), crate::error::AppError> {
    use crate::error::AppError;
    let meta = std::fs::metadata(program).map_err(|e| AppError::from_io(e, program))?;
    #[cfg(target_os = "linux")]
    if program.extension().is_some_and(|e| e == "desktop") {
        return linux::open_with_desktop_file(program, paths);
    }
    let name = program.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    #[cfg(unix)]
    let runnable = {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    };
    #[cfg(windows)]
    let runnable = meta.is_file() && program.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !runnable {
        return Err(AppError::Io(format!("«{name}» no es un programa que se pueda ejecutar.")));
    }
    let mut child = std::process::Command::new(program)
        .args(paths)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| AppError::Io(format!("No se pudo iniciar «{name}»: {e}")))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        collections::{HashMap, HashSet},
        env, fs,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        sync::{Arc, Mutex},
        time::{Duration, Instant},
    };

    use super::AppInfo;
    use crate::{error::AppError, xdg};

    #[derive(Debug, Clone)]
    pub struct DesktopApp {
        pub id: String,
        pub name: String,
        pub exec: Vec<String>,
        pub icon: Option<String>,
        pub path: PathBuf,
        pub mime_types: Vec<String>,
    }

    #[derive(Default)]
    pub struct Registry {
        apps: Vec<DesktopApp>,
        parents: HashMap<String, Vec<String>>,
        aliases: HashMap<String, String>,
        defaults: HashMap<String, Vec<String>>,
        added: HashMap<String, Vec<String>>,
        removed: HashSet<(String, String)>,
    }

    static CACHE: Mutex<Option<(Instant, Arc<Registry>)>> = Mutex::new(None);

    /// La lista se relee como mucho cada 30 s: instalar una app nueva se nota pronto.
    fn registry() -> Arc<Registry> {
        let mut cache = CACHE.lock().expect("registro de aplicaciones");
        if let Some((at, registry)) = cache.as_ref() {
            if at.elapsed() < Duration::from_secs(30) {
                return registry.clone();
            }
        }
        let registry = Arc::new(load());
        *cache = Some((Instant::now(), registry.clone()));
        registry
    }

    fn localized<'a>(pairs: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
        let lang = env::var("LANG").unwrap_or_default();
        let base = lang.split('.').next().unwrap_or("");
        let short = base.split('_').next().unwrap_or("");
        [format!("{key}[{base}]"), format!("{key}[{short}]"), key.to_string()]
            .iter()
            .find_map(|k| pairs.iter().find(|(key, _)| key == k).map(|(_, v)| *v))
    }

    pub fn parse_desktop(text: &str, id: &str, path: &Path, desktops: &[String]) -> Option<DesktopApp> {
        let pairs = xdg::read_group(text, "Desktop Entry");
        let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let truthy = |key: &str| get(key) == Some("true");
        if get("Type") != Some("Application") || truthy("Hidden") || truthy("NoDisplay") || truthy("Terminal") {
            return None;
        }
        if let Some(program) = get("TryExec") {
            xdg::find_program(program)?;
        }
        let list = |key: &str| -> Vec<String> {
            get(key).unwrap_or("").split(';').filter(|v| !v.is_empty()).map(|v| v.to_lowercase()).collect()
        };
        let only = list("OnlyShowIn");
        if !only.is_empty() && !only.iter().any(|d| desktops.contains(d)) {
            return None;
        }
        if list("NotShowIn").iter().any(|d| desktops.contains(d)) {
            return None;
        }
        let exec = xdg::split_exec(get("Exec")?);
        if exec.is_empty() {
            return None;
        }
        Some(DesktopApp {
            id: id.to_string(),
            name: localized(&pairs, "Name")?.to_string(),
            exec,
            icon: get("Icon").map(str::to_string),
            path: path.to_path_buf(),
            mime_types: get("MimeType").unwrap_or("").split(';').filter(|m| !m.is_empty()).map(str::to_string).collect(),
        })
    }

    fn collect_desktop_files(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
        let Ok(read) = fs::read_dir(dir) else { return };
        for entry in read.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_desktop_files(root, &path, out);
            } else if path.extension().is_some_and(|e| e == "desktop") {
                // El id es la ruta relativa con «/» cambiado por «-».
                if let Ok(relative) = path.strip_prefix(root) {
                    out.push((relative.to_string_lossy().replace('/', "-"), path));
                }
            }
        }
    }

    fn read_mimeapps(path: &Path, registry: &mut Registry, defaults_seen: &mut HashSet<String>) {
        let Ok(text) = fs::read_to_string(path) else { return };
        let split = |value: &str| -> Vec<String> { value.split(';').filter(|v| !v.is_empty()).map(str::to_string).collect() };
        for (mime, ids) in xdg::read_group(&text, "Default Applications") {
            if defaults_seen.insert(mime.to_string()) {
                registry.defaults.insert(mime.to_string(), split(ids));
            }
        }
        for (mime, ids) in xdg::read_group(&text, "Added Associations") {
            registry.added.entry(mime.to_string()).or_default().extend(split(ids));
        }
        for (mime, ids) in xdg::read_group(&text, "Removed Associations") {
            for id in split(ids) {
                registry.removed.insert((mime.to_string(), id));
            }
        }
    }

    fn load() -> Registry {
        let mut registry = Registry::default();
        let desktops = xdg::current_desktops();
        let data_dirs = xdg::data_dirs();

        let mut seen = HashSet::new();
        for base in &data_dirs {
            let root = base.join("applications");
            let mut files = Vec::new();
            collect_desktop_files(&root, &root, &mut files);
            files.sort();
            for (id, path) in files {
                if !seen.insert(id.clone()) {
                    continue; // La carpeta de más prioridad manda.
                }
                if let Some(app) = fs::read_to_string(&path).ok().and_then(|t| parse_desktop(&t, &id, &path, &desktops)) {
                    registry.apps.push(app);
                }
            }
        }

        for base in &data_dirs {
            if let Ok(text) = fs::read_to_string(base.join("mime/subclasses")) {
                for line in text.lines() {
                    if let Some((child, parent)) = line.split_once(' ') {
                        registry.parents.entry(child.to_string()).or_default().push(parent.trim().to_string());
                    }
                }
            }
            if let Ok(text) = fs::read_to_string(base.join("mime/aliases")) {
                for line in text.lines() {
                    if let Some((alias, canonical)) = line.split_once(' ') {
                        registry.aliases.insert(alias.to_string(), canonical.trim().to_string());
                    }
                }
            }
        }

        // Orden de la especificación de mimeapps.list, de más a menos prioridad.
        let mut lists = Vec::new();
        let config_home = dirs::config_dir();
        let config_dirs: Vec<PathBuf> = env::var("XDG_CONFIG_DIRS")
            .unwrap_or_else(|_| "/etc/xdg".into())
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from)
            .collect();
        for dir in config_home.iter().chain(config_dirs.iter()) {
            for desktop in &desktops {
                lists.push(dir.join(format!("{desktop}-mimeapps.list")));
            }
            lists.push(dir.join("mimeapps.list"));
        }
        for base in &data_dirs {
            let apps = base.join("applications");
            for desktop in &desktops {
                lists.push(apps.join(format!("{desktop}-mimeapps.list")));
            }
            lists.push(apps.join("mimeapps.list"));
            lists.push(apps.join("defaults.list"));
        }
        let mut defaults_seen = HashSet::new();
        for list in lists {
            read_mimeapps(&list, &mut registry, &mut defaults_seen);
        }
        registry
    }

    /// El tipo MIME del archivo y todos sus «padres» (p. ej. text/x-python → text/plain).
    fn mime_family(registry: &Registry, path: &str, is_dir: bool) -> Vec<String> {
        let mut pending: Vec<String> = if is_dir {
            vec!["inode/directory".into()]
        } else {
            let guessed: Vec<String> = mime_guess::from_path(path).iter_raw().map(str::to_string).collect();
            if guessed.is_empty() { vec!["application/octet-stream".into()] } else { guessed }
        };
        let mut family = Vec::new();
        while let Some(mime) = pending.pop() {
            let mime = registry.aliases.get(&mime).cloned().unwrap_or(mime);
            if family.contains(&mime) {
                continue;
            }
            if mime.starts_with("text/") && mime != "text/plain" {
                pending.push("text/plain".into());
            }
            if let Some(parents) = registry.parents.get(&mime) {
                pending.extend(parents.iter().cloned());
            }
            family.push(mime);
        }
        family
    }

    fn handles(registry: &Registry, app: &DesktopApp, family: &[String]) -> bool {
        family.iter().any(|mime| {
            !registry.removed.contains(&(mime.clone(), app.id.clone()))
                && (app.mime_types.contains(mime) || registry.added.get(mime).is_some_and(|ids| ids.contains(&app.id)))
        })
    }

    fn default_for(registry: &Registry, family: &[String]) -> Option<String> {
        family.iter().find_map(|mime| {
            registry
                .defaults
                .get(mime)?
                .iter()
                .find(|id| registry.apps.iter().any(|a| &a.id == *id))
                .cloned()
        })
    }

    pub fn default_app_for_mime(mime: &str) -> Option<String> {
        default_for(&registry(), &[mime.to_string()])
    }

    /// Tamaños para menús y listas (iconos pequeños nítidos).
    const MENU_SIZES: &[&str] = &["48x48", "64x64", "scalable", "32x32", "96x96", "128x128", "256x256", "24x24"];
    /// Tamaños para las vistas de iconos grandes del explorador.
    const LARGE_SIZES: &[&str] = &["scalable", "256x256", "128x128", "96x96", "64x64", "48x48", "32x32"];

    fn icon_path(icon: &str) -> Option<String> {
        icon_path_in(icon, MENU_SIZES)
    }

    /// Icono declarado por un lanzador .desktop (se muestra como su miniatura).
    pub fn desktop_file_icon(path: &Path) -> Option<String> {
        let text = fs::read_to_string(path).ok()?;
        let icon = xdg::read_group(&text, "Desktop Entry").into_iter().find(|(key, _)| *key == "Icon")?.1.trim().to_string();
        if icon.is_empty() {
            return None;
        }
        icon_path_in(&icon, LARGE_SIZES)
    }

    fn icon_path_in(icon: &str, sizes: &[&str]) -> Option<String> {
        if icon.starts_with('/') {
            return Path::new(icon).is_file().then(|| icon.to_string());
        }
        let mut bases: Vec<PathBuf> = xdg::data_dirs().into_iter().map(|d| d.join("icons")).collect();
        bases.extend(dirs::home_dir().map(|h| h.join(".icons")));
        for base in &bases {
            for theme in ["hicolor", "Yaru", "Adwaita", "breeze"] {
                for size in sizes {
                    for ext in ["png", "svg"] {
                        let candidate = base.join(theme).join(size).join("apps").join(format!("{icon}.{ext}"));
                        if candidate.is_file() {
                            return Some(candidate.to_string_lossy().into_owned());
                        }
                    }
                }
            }
            for ext in ["png", "svg"] {
                let flat = base.join(format!("{icon}.{ext}"));
                if flat.is_file() {
                    return Some(flat.to_string_lossy().into_owned());
                }
            }
        }
        ["png", "svg"]
            .iter()
            .map(|ext| PathBuf::from(format!("/usr/share/pixmaps/{icon}.{ext}")))
            .find(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned())
    }

    /// Aplicaciones que abren todos los archivos elegidos; la predeterminada primero.
    pub fn apps_for(paths: &[PathBuf]) -> Result<Vec<AppInfo>, AppError> {
        if paths.is_empty() {
            return Ok(Vec::new());
        }
        let registry = registry();
        let families: Vec<Vec<String>> = paths
            .iter()
            .map(|p| mime_family(&registry, &p.to_string_lossy(), p.is_dir()))
            .collect();
        let default = default_for(&registry, &families[0]);
        let mut found: Vec<AppInfo> = registry
            .apps
            .iter()
            .filter(|app| families.iter().all(|family| handles(&registry, app, family)))
            .map(|app| AppInfo {
                id: app.id.clone(),
                name: app.name.clone(),
                icon: app.icon.as_deref().and_then(icon_path),
                is_default: default.as_deref() == Some(app.id.as_str()),
            })
            .collect();
        found.sort_by(|a, b| b.is_default.cmp(&a.is_default).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        found.dedup_by(|a, b| a.name == b.name && !a.is_default && !b.is_default);
        Ok(found)
    }

    /// Construye las órdenes de la línea Exec con los códigos de campo de la especificación.
    pub fn command_lines(app: &DesktopApp, paths: &[PathBuf]) -> Vec<Vec<String>> {
        let uri = |p: &PathBuf| url::Url::from_file_path(p).map(|u| u.to_string()).unwrap_or_else(|_| p.to_string_lossy().into_owned());
        let path = |p: &PathBuf| p.to_string_lossy().into_owned();
        let takes_list = app.exec.iter().any(|a| a == "%F" || a == "%U");
        let takes_one = app.exec.iter().any(|a| a.contains("%f") || a.contains("%u"));
        let groups: Vec<Vec<PathBuf>> = if takes_list || !takes_one {
            vec![paths.to_vec()]
        } else {
            paths.iter().map(|p| vec![p.clone()]).collect()
        };
        groups
            .into_iter()
            .map(|group| {
                let mut args = Vec::new();
                for arg in &app.exec {
                    match arg.as_str() {
                        "%F" => args.extend(group.iter().map(path)),
                        "%U" => args.extend(group.iter().map(uri)),
                        "%i" => {
                            if let Some(icon) = &app.icon {
                                args.push("--icon".into());
                                args.push(icon.clone());
                            }
                        }
                        "%d" | "%D" | "%n" | "%N" | "%v" | "%m" => {}
                        _ => {
                            let first = group.first();
                            let expanded = arg
                                .replace("%%", "\u{0}")
                                .replace("%f", &first.map(path).unwrap_or_default())
                                .replace("%u", &first.map(uri).unwrap_or_default())
                                .replace("%c", &app.name)
                                .replace("%k", &app.path.to_string_lossy())
                                .replace('\u{0}', "%");
                            if !expanded.is_empty() {
                                args.push(expanded);
                            }
                        }
                    }
                }
                if !takes_list && !takes_one {
                    args.extend(group.iter().map(path));
                }
                args
            })
            .collect()
    }

    /// Todas las aplicaciones instaladas, para «Elegir otra aplicación…».
    pub fn all_apps() -> Result<Vec<AppInfo>, AppError> {
        let registry = registry();
        let mut list: Vec<AppInfo> = registry
            .apps
            .iter()
            .map(|app| AppInfo { id: app.id.clone(), name: app.name.clone(), icon: app.icon.as_deref().and_then(icon_path), is_default: false })
            .collect();
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(list)
    }

    /// «Usar siempre esta aplicación»: la fija como predeterminada para el tipo
    /// del archivo de ejemplo con xdg-mime (escribe ~/.config/mimeapps.list).
    pub fn set_default(app_id: &str, sample: &Path) -> Result<(), AppError> {
        let registry = registry();
        if !registry.apps.iter().any(|a| a.id == app_id) {
            return Err(AppError::Io(format!("La aplicación «{app_id}» ya no está instalada.")));
        }
        let mime = mime_family(&registry, &sample.to_string_lossy(), sample.is_dir())
            .into_iter()
            .next()
            .ok_or_else(|| AppError::Io("No se reconoce el tipo de archivo.".into()))?;
        let program = xdg::find_program("xdg-mime").ok_or_else(|| AppError::Io("Falta la herramienta xdg-mime.".into()))?;
        let status = Command::new(program)
            .args(["default", app_id, &mime])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| AppError::Io(format!("No se pudo cambiar la aplicación predeterminada: {e}")))?;
        if !status.success() {
            return Err(AppError::Io("xdg-mime no pudo cambiar la aplicación predeterminada.".into()));
        }
        // La próxima consulta relee las preferencias.
        *CACHE.lock().expect("registro de aplicaciones") = None;
        Ok(())
    }

    pub fn open_with(app_id: &str, paths: &[PathBuf]) -> Result<(), AppError> {
        let registry = registry();
        let app = registry
            .apps
            .iter()
            .find(|a| a.id == app_id)
            .ok_or_else(|| AppError::Io(format!("La aplicación «{app_id}» ya no está instalada.")))?;
        launch(app, paths)
    }

    /// Un .desktop elegido a mano: se acepta aunque esté oculto en los menús.
    pub fn open_with_desktop_file(file: &Path, paths: &[PathBuf]) -> Result<(), AppError> {
        let text = fs::read_to_string(file).map_err(|e| AppError::from_io(e, file))?;
        let pairs = xdg::read_group(&text, "Desktop Entry");
        let get = |key: &str| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
        let exec = get("Exec").map(xdg::split_exec).filter(|e| !e.is_empty());
        let (Some(exec), Some("Application")) = (exec, get("Type")) else {
            return Err(AppError::Io(format!(
                "«{}» no describe una aplicación que se pueda abrir.",
                file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            )));
        };
        let app = DesktopApp {
            id: file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            name: localized(&pairs, "Name").unwrap_or("la aplicación").to_string(),
            exec,
            icon: get("Icon").map(str::to_string),
            path: file.to_path_buf(),
            mime_types: Vec::new(),
        };
        launch(&app, paths)
    }

    fn launch(app: &DesktopApp, paths: &[PathBuf]) -> Result<(), AppError> {
        for args in command_lines(app, paths) {
            let Some((program, rest)) = args.split_first() else { continue };
            let mut child = Command::new(program)
                .args(rest)
                .current_dir(dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")))
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| AppError::Io(format!("No se pudo iniciar «{}»: {e}", app.name)))?;
            // Se espera en segundo plano para que el proceso no quede «zombi».
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn app(exec: &str) -> DesktopApp {
            DesktopApp {
                id: "visor.desktop".into(),
                name: "Visor".into(),
                exec: xdg::split_exec(exec),
                icon: Some("visor".into()),
                path: PathBuf::from("/usr/share/applications/visor.desktop"),
                mime_types: vec!["image/png".into()],
            }
        }

        #[test]
        fn field_codes_expand_per_spec() {
            let files = [PathBuf::from("/fotos/a b.png"), PathBuf::from("/fotos/c.png")];
            assert_eq!(command_lines(&app("visor %F"), &files), [vec!["visor", "/fotos/a b.png", "/fotos/c.png"]]);
            assert_eq!(command_lines(&app("visor %U"), &files)[0][1], "file:///fotos/a%20b.png");
            // %f solo admite un archivo: una orden por archivo.
            assert_eq!(command_lines(&app("visor --nuevo %f"), &files).len(), 2);
            assert_eq!(command_lines(&app("visor %i %c"), &files[..1]), [vec!["visor", "--icon", "visor", "Visor", "/fotos/a b.png"]]);
        }

        #[test]
        fn desktop_entries_respect_visibility_rules() {
            let path = Path::new("/x.desktop");
            let ok = "[Desktop Entry]\nType=Application\nName=Visor\nName[es]=Visor de fotos\nExec=sh %f\nMimeType=image/png;\n";
            let parsed = parse_desktop(ok, "x.desktop", path, &["gnome".into()]).unwrap();
            assert_eq!(parsed.mime_types, ["image/png"]);
            for hidden in ["NoDisplay=true", "Hidden=true", "Terminal=true", "OnlyShowIn=KDE;", "NotShowIn=GNOME;", "TryExec=no-existe-xyz"] {
                let text = format!("{ok}{hidden}\n");
                assert!(parse_desktop(&text, "x.desktop", path, &["gnome".into()]).is_none(), "{hidden}");
            }
        }

        /// Diagnóstico manual: OPEN_WITH_FILES="a.png:b.pdf" cargo test diagnose_open_with -- --ignored --nocapture
        #[test]
        #[ignore]
        fn diagnose_open_with() {
            for file in env::var("OPEN_WITH_FILES").unwrap_or_default().split(':').filter(|f| !f.is_empty()) {
                let apps = apps_for(&[PathBuf::from(file)]).unwrap();
                eprintln!("{file}:");
                for app in apps {
                    eprintln!("  {}{} [{}] icono={:?}", if app.is_default { "* " } else { "  " }, app.name, app.id, app.icon.is_some());
                }
            }
            eprintln!("capacidades: {:?}", crate::system::capabilities());
        }

        #[test]
        fn mime_family_includes_parents() {
            let mut registry = Registry::default();
            registry.aliases.insert("application/x-sh".into(), "application/x-shellscript".into());
            registry.parents.insert("application/x-shellscript".into(), vec!["application/x-executable".into(), "text/plain".into()]);
            let family = mime_family(&registry, "/x/script.sh", false);
            assert!(family.contains(&"text/plain".to_string()), "{family:?}");
            assert_eq!(mime_family(&registry, "/x", true), ["inode/directory"]);
        }
    }
}
