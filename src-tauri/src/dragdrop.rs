//! Arrastrar archivos: sacarlos de la ventana a otra aplicación (o a otra
//! carpeta de esta misma) y decidir si lo que se suelta dentro se mueve o se copia.
//!
//! El arrastre es el del sistema, así que lo entienden el Explorador de Windows,
//! el escritorio, el navegador o el gestor de archivos de Linux. Al soltar en esta
//! ventana, Tauri entrega las rutas (evento de arrastrar y soltar) y la interfaz
//! llama a `drop_mode` para saber qué hacer.

use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, WebviewWindow};

use crate::error::AppError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DropMode {
    Copy,
    Move,
}

/// Como el Explorador: Ctrl copia, Mayús mueve y, sin teclas, se mueve dentro de
/// la misma unidad y se copia a otra.
pub fn decide(ctrl: bool, shift: bool, same_volume: bool) -> DropMode {
    match (ctrl, shift) {
        (true, false) => DropMode::Copy,
        (false, true) => DropMode::Move,
        _ if same_volume => DropMode::Move,
        _ => DropMode::Copy,
    }
}

/// ¿Están en la misma unidad? (mover entre unidades es copiar y borrar).
pub fn same_volume(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let dev = |p: &Path| p.metadata().ok().map(|m| m.dev());
        return matches!((dev(a), dev(b)), (Some(x), Some(y)) if x == y);
    }
    #[allow(unreachable_code)]
    {
        let root = |p: &Path| match p.components().next() {
            Some(Component::Prefix(prefix)) => Some(prefix.as_os_str().to_string_lossy().to_lowercase()),
            _ => None,
        };
        matches!((root(a), root(b)), (Some(x), Some(y)) if x == y)
    }
}

fn existing(paths: Vec<String>) -> Result<Vec<PathBuf>, AppError> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    if paths.is_empty() {
        return Err(AppError::Io("No hay nada que arrastrar.".into()));
    }
    if let Some(bad) = paths.iter().find(|p| !p.is_absolute() || !p.exists()) {
        return Err(AppError::InvalidPath(bad.to_string_lossy().into_owned()));
    }
    Ok(paths)
}

/// Empieza a arrastrar `paths` con el botón izquierdo todavía pulsado. Vuelve en
/// seguida: el arrastre sigue en el hilo de la ventana hasta que se suelta.
#[tauri::command]
pub async fn start_drag(app: AppHandle, window: WebviewWindow, paths: Vec<String>) -> Result<(), AppError> {
    let paths = existing(paths)?;
    imp::start(&app, &window, paths)
}

/// Qué hacer con lo que se acaba de soltar en `destination`.
#[tauri::command]
pub async fn drop_mode(app: AppHandle, sources: Vec<String>, destination: String) -> Result<DropMode, AppError> {
    let (ctrl, shift) = imp::modifier_keys(&app);
    let destination = PathBuf::from(destination);
    let same = sources.iter().all(|s| same_volume(Path::new(s), &destination));
    Ok(decide(ctrl, shift, same))
}

#[cfg(windows)]
mod imp {
    use std::path::PathBuf;

    use tauri::{AppHandle, WebviewWindow};

    use crate::error::AppError;

    pub fn start(app: &AppHandle, window: &WebviewWindow, paths: Vec<PathBuf>) -> Result<(), AppError> {
        let hwnd = window.hwnd().map_err(|e| AppError::Io(e.to_string()))?.0 as isize;
        // El hilo de la ventana ya tiene OLE iniciado (lo necesita para recibir
        // archivos), y el arrastre tiene que hacerse ahí.
        app.run_on_main_thread(move || {
            if let Err(e) = crate::win::drag_files(hwnd, &paths) {
                eprintln!("No se pudo arrastrar: {e}");
            }
        })
        .map_err(|e| AppError::Io(e.to_string()))
    }

    pub fn modifier_keys(_app: &AppHandle) -> (bool, bool) {
        crate::win::modifier_keys()
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use std::{cell::RefCell, path::PathBuf, rc::Rc, sync::mpsc, time::Duration};

    use gtk::{TargetEntry, TargetFlags, TargetList, gdk, glib, prelude::*};
    use tauri::{AppHandle, WebviewWindow};

    use crate::error::AppError;

    pub fn start(app: &AppHandle, window: &WebviewWindow, paths: Vec<PathBuf>) -> Result<(), AppError> {
        let window = window.clone();
        app.run_on_main_thread(move || {
            let Ok(gtk_window) = window.gtk_window() else { return };
            let widget: gtk::Widget = gtk_window.upcast();
            let uris = crate::clipboard::uri_list(&paths);
            let targets = TargetList::new(&[TargetEntry::new(crate::clipboard::URI_LIST_TARGET, TargetFlags::empty(), 0)]);

            // Los manejadores viven lo que dura este arrastre.
            let ids: Rc<RefCell<Vec<glib::SignalHandlerId>>> = Rc::default();
            let get = widget.connect_drag_data_get(move |_, _, data, _, _| {
                data.set(&data.target(), 8, uris.as_bytes());
            });
            let held = ids.clone();
            let end = widget.connect_drag_end(move |w, _| {
                for id in held.borrow_mut().drain(..) {
                    w.disconnect(id);
                }
            });
            ids.borrow_mut().extend([get, end]);
            // -1, -1: desde donde está el puntero.
            widget.drag_begin_with_coordinates(&targets, gdk::DragAction::COPY | gdk::DragAction::MOVE, 1, None, -1, -1);
        })
        .map_err(|e| AppError::Io(e.to_string()))
    }

    pub fn modifier_keys(app: &AppHandle) -> (bool, bool) {
        let (tx, rx) = mpsc::channel();
        let sent = app.run_on_main_thread(move || {
            let state = gdk::Display::default()
                .and_then(|d| gdk::Keymap::for_display(&d))
                .map(|k| gdk::ModifierType::from_bits_truncate(k.modifier_state()))
                .unwrap_or_else(gdk::ModifierType::empty);
            let _ = tx.send((
                state.contains(gdk::ModifierType::CONTROL_MASK),
                state.contains(gdk::ModifierType::SHIFT_MASK),
            ));
        });
        if sent.is_err() {
            return (false, false);
        }
        rx.recv_timeout(Duration::from_secs(1)).unwrap_or((false, false))
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::path::PathBuf;

    use tauri::{AppHandle, WebviewWindow};

    use crate::error::AppError;

    pub fn start(_: &AppHandle, _: &WebviewWindow, _: Vec<PathBuf>) -> Result<(), AppError> {
        Err(AppError::Io("Arrastrar archivos fuera no está disponible en este sistema.".into()))
    }

    pub fn modifier_keys(_: &AppHandle) -> (bool, bool) {
        (false, false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;

    #[test]
    fn keys_win_and_otherwise_the_drive_decides() {
        assert_eq!(decide(true, false, true), DropMode::Copy);
        assert_eq!(decide(false, true, false), DropMode::Move);
        assert_eq!(decide(false, false, true), DropMode::Move);
        assert_eq!(decide(false, false, false), DropMode::Copy);
        // Ctrl+Mayús es «crear acceso directo» en Windows: aquí, lo de siempre.
        assert_eq!(decide(true, true, false), DropMode::Copy);
    }

    #[test]
    fn folders_on_the_same_drive_are_the_same_volume() {
        let tmp = TempDir::new("arrastrar");
        let a = tmp.0.join("a");
        std::fs::create_dir(&a).unwrap();
        assert!(same_volume(&a, &tmp.0));
        #[cfg(windows)]
        assert!(!same_volume(Path::new(r"C:\x"), Path::new(r"\\servidor\recurso\y")));
    }
}
