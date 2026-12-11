//! Archivos en el portapapeles del sistema, para copiar y pegar con otras
//! aplicaciones (el Explorador, Nautilus, Dolphin, un chat…).
//!
//! - Windows: `CF_HDROP` (la lista de archivos) y «Preferred DropEffect»
//!   (copiar o mover), los mismos formatos que pone el Explorador.
//! - Linux: GTK, que funciona igual en X11 y en Wayland, con los formatos de
//!   los gestores de archivos: `x-special/gnome-copied-files` (GNOME, Nemo,
//!   Caja, Thunar), `text/uri-list` más `application/x-kde-cutselection`
//!   (KDE) y texto con las rutas para pegar en un editor.

use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::AppHandle;

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileClipboard {
    pub paths: Vec<String>,
    /// Se cortó (al pegar se mueve) en vez de copiarse.
    pub cut: bool,
}

/// Pone los archivos en el portapapeles del sistema.
pub fn write(app: &AppHandle, paths: &[String], cut: bool) -> Result<(), AppError> {
    let files: Vec<PathBuf> = paths.iter().map(PathBuf::from).filter(|p| p.is_absolute()).collect();
    if files.is_empty() {
        return Err(AppError::Io("No hay archivos que poner en el portapapeles.".into()));
    }
    imp::write(app, &files, cut)
}

/// Los archivos que haya en el portapapeles del sistema (de esta u otra
/// aplicación). Solo se devuelven los que siguen existiendo.
pub fn read(app: &AppHandle) -> Result<Option<FileClipboard>, AppError> {
    Ok(imp::read(app)?.and_then(|mut clip| {
        clip.paths.retain(|p| Path::new(p).exists());
        (!clip.paths.is_empty()).then_some(clip)
    }))
}

/// Tras pegar lo cortado, el portapapeles se vacía (como en el Explorador),
/// pero solo si todavía tiene esos mismos archivos.
pub fn clear_if(app: &AppHandle, paths: &[String]) -> Result<(), AppError> {
    match imp::read(app)? {
        Some(clip) if same_files(&clip.paths, paths) => imp::clear(app),
        _ => Ok(()),
    }
}

fn same_files(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().all(|p| b.contains(p))
}

// --- formatos de texto (Linux), puros para poder probarlos en cualquier sistema ---

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const GNOME_TARGET: &str = "x-special/gnome-copied-files";
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) const URI_LIST_TARGET: &str = "text/uri-list";
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const KDE_CUT_TARGET: &str = "application/x-kde-cutselection";

fn file_uri(path: &Path) -> Option<String> {
    url::Url::from_file_path(path).ok().map(String::from)
}

/// `copy\nfile:///a\nfile:///b` (o `cut`), como Nautilus.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn gnome_copied_files(paths: &[PathBuf], cut: bool) -> String {
    let mut text = String::from(if cut { "cut" } else { "copy" });
    for uri in paths.iter().filter_map(|p| file_uri(p)) {
        text.push('\n');
        text.push_str(&uri);
    }
    text
}

/// Una URI por línea con fin de línea CRLF (RFC 2483).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn uri_list(paths: &[PathBuf]) -> String {
    paths.iter().filter_map(|p| file_uri(p)).map(|uri| uri + "\r\n").collect()
}

fn path_from_uri(uri: &str) -> Option<String> {
    let url = url::Url::parse(uri.trim()).ok()?;
    if url.scheme() != "file" {
        return None;
    }
    url.to_file_path().ok().map(|p| p.to_string_lossy().into_owned())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_gnome(text: &str) -> Option<FileClipboard> {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let cut = match lines.next()? {
        "cut" => true,
        "copy" => false,
        _ => return None,
    };
    let paths: Vec<String> = lines.filter_map(path_from_uri).collect();
    (!paths.is_empty()).then_some(FileClipboard { paths, cut })
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn parse_uri_list(text: &str, cut: bool) -> Option<FileClipboard> {
    let paths: Vec<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(path_from_uri)
        .collect();
    (!paths.is_empty()).then_some(FileClipboard { paths, cut })
}

// --- Windows ------------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    use std::{os::windows::ffi::OsStrExt, path::PathBuf, thread, time::Duration};

    use tauri::{AppHandle, Manager};
    use windows::{
        Win32::{
            Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND, POINT},
            System::{
                DataExchange::{
                    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
                    RegisterClipboardFormatW, SetClipboardData,
                },
                Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
                Ole::CF_HDROP,
            },
            UI::Shell::{DROPFILES, DragQueryFileW, HDROP},
        },
        core::w,
    };

    use super::FileClipboard;
    use crate::error::AppError;

    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;
    const DROPEFFECT_LINK: u32 = 4;

    fn owner(app: &AppHandle) -> Option<HWND> {
        app.get_webview_window("main").and_then(|w| w.hwnd().ok())
    }

    /// El portapapeles abierto; se cierra al salir del ámbito. Otra aplicación
    /// puede tenerlo abierto un instante: se reintenta un poco.
    struct Open;

    impl Open {
        fn new(app: &AppHandle) -> Result<Self, AppError> {
            let hwnd = owner(app);
            for _ in 0..20 {
                if unsafe { OpenClipboard(hwnd) }.is_ok() {
                    return Ok(Open);
                }
                thread::sleep(Duration::from_millis(25));
            }
            Err(AppError::Io("Otra aplicación está usando el portapapeles. Inténtalo de nuevo.".into()))
        }
    }

    impl Drop for Open {
        fn drop(&mut self) {
            let _ = unsafe { CloseClipboard() };
        }
    }

    fn preferred_effect() -> u32 {
        unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
    }

    /// Copia los bytes a memoria global y se la entrega al portapapeles, que
    /// pasa a ser su dueño.
    fn set(format: u32, bytes: &[u8]) -> Result<(), AppError> {
        let failed = || AppError::Io("No se pudo poner los archivos en el portapapeles.".into());
        unsafe {
            let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|_| failed())?;
            let target = GlobalLock(memory);
            if target.is_null() {
                let _ = GlobalFree(Some(memory));
                return Err(failed());
            }
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
            let _ = GlobalUnlock(memory);
            if SetClipboardData(format, Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
                return Err(failed());
            }
        }
        Ok(())
    }

    pub fn write(app: &AppHandle, paths: &[PathBuf], cut: bool) -> Result<(), AppError> {
        // DROPFILES seguido de las rutas en UTF-16, cada una terminada en 0, y un 0 final.
        let header = DROPFILES {
            pFiles: size_of::<DROPFILES>() as u32,
            pt: POINT::default(),
            fNC: false.into(),
            fWide: true.into(),
        };
        let mut bytes =
            unsafe { std::slice::from_raw_parts((&raw const header).cast::<u8>(), size_of::<DROPFILES>()) }.to_vec();
        for path in paths {
            for unit in path.as_os_str().encode_wide().chain([0]) {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0, 0]);
        // El Explorador usa copiar|vincular al copiar y mover al cortar.
        let effect = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | DROPEFFECT_LINK };

        let _open = Open::new(app)?;
        unsafe { EmptyClipboard() }.map_err(|e| AppError::Io(format!("No se pudo vaciar el portapapeles: {}", e.message())))?;
        set(u32::from(CF_HDROP.0), &bytes)?;
        set(preferred_effect(), &effect.to_le_bytes())
    }

    pub fn read(app: &AppHandle) -> Result<Option<FileClipboard>, AppError> {
        if unsafe { IsClipboardFormatAvailable(u32::from(CF_HDROP.0)) }.is_err() {
            return Ok(None);
        }
        let _open = Open::new(app)?;
        let Ok(handle) = (unsafe { GetClipboardData(u32::from(CF_HDROP.0)) }) else {
            return Ok(None);
        };
        let drop = HDROP(handle.0);
        let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
        let mut paths = Vec::new();
        for i in 0..count {
            let len = unsafe { DragQueryFileW(drop, i, None) } as usize;
            let mut buf = vec![0u16; len + 1];
            let written = unsafe { DragQueryFileW(drop, i, Some(&mut buf)) } as usize;
            paths.push(String::from_utf16_lossy(&buf[..written.min(len)]));
        }
        let effect = unsafe { GetClipboardData(preferred_effect()) }.ok().and_then(|h| unsafe {
            let memory = HGLOBAL(h.0);
            let data = GlobalLock(memory).cast::<u32>();
            if data.is_null() {
                return None;
            }
            let value = data.read_unaligned();
            let _ = GlobalUnlock(memory);
            Some(value)
        });
        let cut = effect.is_some_and(|e| e & DROPEFFECT_MOVE != 0 && e & DROPEFFECT_COPY == 0);
        Ok((!paths.is_empty()).then_some(FileClipboard { paths, cut }))
    }

    pub fn clear(app: &AppHandle) -> Result<(), AppError> {
        let _open = Open::new(app)?;
        unsafe { EmptyClipboard() }.map_err(|e| AppError::Io(e.message()))
    }
}

// --- Linux ---------------------------------------------------------------------------------

#[cfg(target_os = "linux")]
mod imp {
    use std::{
        path::PathBuf,
        sync::mpsc,
        time::{Duration, Instant},
    };

    use gtk::{TargetEntry, TargetFlags, gdk, glib::translate::ToGlibPtr};
    use tauri::AppHandle;

    use super::{FileClipboard, GNOME_TARGET, KDE_CUT_TARGET, URI_LIST_TARGET};
    use crate::error::AppError;

    /// Los formatos que se piden al leer, en este orden.
    const READ_TARGETS: [&str; 3] = [GNOME_TARGET, URI_LIST_TARGET, KDE_CUT_TARGET];

    /// GTK solo se puede usar desde el hilo de la ventana.
    fn on_main<T: Send + 'static>(app: &AppHandle, f: impl FnOnce() -> T + Send + 'static) -> Result<T, AppError> {
        let (tx, rx) = mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(f());
        })
        .map_err(|e| AppError::Io(format!("No se pudo usar el portapapeles: {e}")))?;
        rx.recv_timeout(Duration::from_secs(3))
            .map_err(|_| AppError::Io("El portapapeles no respondió.".into()))
    }

    fn clipboard() -> gtk::Clipboard {
        gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD)
    }

    /// Ofrece los archivos en todos los formatos; GTK los entrega cuando otra
    /// aplicación pega (mientras tanto los guarda el cierre).
    pub(super) fn offer(board: &gtk::Clipboard, paths: &[PathBuf], cut: bool) -> bool {
        let gnome = super::gnome_copied_files(paths, cut);
        let uris = super::uri_list(paths);
        let text = paths.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>().join("\n");
        let none = TargetFlags::empty();
        let targets = [
            TargetEntry::new(GNOME_TARGET, none, 0),
            TargetEntry::new(URI_LIST_TARGET, none, 1),
            TargetEntry::new(KDE_CUT_TARGET, none, 2),
            TargetEntry::new("UTF8_STRING", none, 3),
            TargetEntry::new("text/plain;charset=utf-8", none, 3),
            TargetEntry::new("text/plain", none, 3),
        ];
        let ok = board.set_with_data(&targets, move |_, selection, info| match info {
            0 => selection.set(&selection.target(), 8, gnome.as_bytes()),
            1 => selection.set(&selection.target(), 8, uris.as_bytes()),
            2 => selection.set(&selection.target(), 8, if cut { b"1" } else { b"0" }),
            _ => {
                selection.set_text(&text);
            }
        });
        // Si hay gestor de portapapeles, que conserve los archivos al cerrar la app
        // (gtk-rs no envuelve esta función: se llama a GTK directamente).
        if ok {
            unsafe { gtk::ffi::gtk_clipboard_set_can_store(board.to_glib_none().0, std::ptr::null(), 0) };
        }
        ok
    }

    /// Pide los tres formatos a la vez; cada respuesta llega por el canal con su
    /// posición en READ_TARGETS (vacía si la aplicación dueña no lo tiene).
    pub(super) fn request(board: &gtk::Clipboard, tx: &mpsc::Sender<(usize, String)>) {
        for (i, target) in READ_TARGETS.into_iter().enumerate() {
            let tx = tx.clone();
            board.request_contents(&gdk::Atom::intern(target), move |_, selection| {
                let data = if selection.length() > 0 { selection.data() } else { Vec::new() };
                let _ = tx.send((i, String::from_utf8_lossy(&data).into_owned()));
            });
        }
    }

    /// Lo de GNOME si lo hay; si no, la lista de URIs (KDE dice aparte si se cortó).
    pub(super) fn decide(got: &[Option<String>; 3]) -> Option<FileClipboard> {
        let text = |i: usize| got[i].as_deref().filter(|t| !t.trim().is_empty());
        if let Some(found) = text(0).and_then(super::parse_gnome) {
            return Some(found);
        }
        let cut = text(2).is_some_and(|t| t.trim() == "1");
        text(1).and_then(|t| super::parse_uri_list(t, cut))
    }

    pub fn write(app: &AppHandle, paths: &[PathBuf], cut: bool) -> Result<(), AppError> {
        let paths = paths.to_vec();
        if on_main(app, move || offer(&clipboard(), &paths, cut))? {
            Ok(())
        } else {
            Err(AppError::Io("No se pudo poner los archivos en el portapapeles.".into()))
        }
    }

    pub fn read(app: &AppHandle) -> Result<Option<FileClipboard>, AppError> {
        let (tx, rx) = mpsc::channel();
        on_main(app, move || request(&clipboard(), &tx))?;
        let mut got: [Option<String>; 3] = [None, None, None];
        let deadline = Instant::now() + Duration::from_millis(1500);
        for _ in 0..READ_TARGETS.len() {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok((i, text)) => got[i] = Some(text),
                Err(_) => break,
            }
        }
        Ok(decide(&got))
    }

    pub fn clear(app: &AppHandle) -> Result<(), AppError> {
        on_main(app, || clipboard().clear())
    }
}

// --- otros sistemas ----------------------------------------------------------------------

#[cfg(not(any(windows, target_os = "linux")))]
mod imp {
    use std::path::PathBuf;

    use tauri::AppHandle;

    use super::FileClipboard;
    use crate::error::AppError;

    pub fn write(_: &AppHandle, _: &[PathBuf], _: bool) -> Result<(), AppError> {
        Err(AppError::Io("El portapapeles de archivos no está disponible en este sistema.".into()))
    }

    pub fn read(_: &AppHandle) -> Result<Option<FileClipboard>, AppError> {
        Ok(None)
    }

    pub fn clear(_: &AppHandle) -> Result<(), AppError> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<PathBuf> {
        let base = std::env::temp_dir();
        vec![base.join("foto de verano.jpg"), base.join("informe ñ.pdf")]
    }

    #[test]
    fn gnome_format_round_trips_copy_and_cut() {
        let paths = sample();
        let names: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        for cut in [false, true] {
            let text = gnome_copied_files(&paths, cut);
            assert!(text.starts_with(if cut { "cut\nfile:" } else { "copy\nfile:" }));
            assert!(text.contains("%20"), "los espacios van codificados: {text}");
            assert_eq!(parse_gnome(&text), Some(FileClipboard { paths: names.clone(), cut }));
        }
    }

    #[test]
    fn uri_lists_from_other_apps_are_understood() {
        let paths = sample();
        let names: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let text = format!("# comentario\r\n{}https://example.com/no-es-un-archivo\r\n", uri_list(&paths));
        assert_eq!(parse_uri_list(&text, true), Some(FileClipboard { paths: names, cut: true }));
        assert_eq!(parse_uri_list("solo texto", false), None);
        assert_eq!(parse_gnome("hola\nfile:///x"), None);
    }

    /// Con un servidor X de verdad y `xclip` como «otra aplicación»:
    /// `xvfb-run -a cargo test -- --ignored portapapeles`.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore = "necesita una pantalla X (xvfb-run) y xclip"]
    fn portapapeles_gtk_con_otra_aplicacion() {
        use std::{
            io::Write,
            process::{Command, Stdio},
            sync::mpsc,
            time::{Duration, Instant},
        };

        gtk::init().expect("GTK necesita una pantalla");
        let board = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        let pump_until = |done: &mut dyn FnMut() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !done() && Instant::now() < deadline {
                while gtk::events_pending() {
                    gtk::main_iteration_do(false);
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        // Otra aplicación pega: se le sirve lo pedido mientras GTK atiende eventos.
        let paste_in_other_app = |target: &str| -> String {
            let child = Command::new("xclip")
                .args(["-o", "-selection", "clipboard", "-t", target])
                .stdout(Stdio::piped())
                .spawn()
                .expect("xclip");
            let child = std::cell::RefCell::new(Some(child));
            let mut output = None;
            pump_until(&mut || {
                let mut slot = child.borrow_mut();
                if let Some(c) = slot.as_mut() {
                    if c.try_wait().unwrap().is_some() {
                        output = Some(slot.take().unwrap().wait_with_output().unwrap());
                    }
                }
                output.is_some()
            });
            String::from_utf8(output.expect("xclip no terminó").stdout).unwrap()
        };

        // 1) Copiar en el explorador y pegar en otra aplicación.
        let paths = vec![PathBuf::from("/tmp/foto de verano.jpg"), PathBuf::from("/tmp/informe.pdf")];
        assert!(imp::offer(&board, &paths, true));
        assert_eq!(paste_in_other_app(GNOME_TARGET), "cut\nfile:///tmp/foto%20de%20verano.jpg\nfile:///tmp/informe.pdf");
        assert_eq!(paste_in_other_app(URI_LIST_TARGET), "file:///tmp/foto%20de%20verano.jpg\r\nfile:///tmp/informe.pdf\r\n");
        assert_eq!(paste_in_other_app(KDE_CUT_TARGET), "1");
        assert_eq!(paste_in_other_app("UTF8_STRING"), "/tmp/foto de verano.jpg\n/tmp/informe.pdf");

        // 2) Copiar en otra aplicación (como Dolphin: solo la lista de URIs) y leerlo aquí.
        let mut xclip = Command::new("xclip")
            .args(["-i", "-selection", "clipboard", "-t", "text/uri-list"])
            .stdin(Stdio::piped())
            // Se queda en segundo plano sirviendo la selección: sin heredar la salida del test.
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("xclip");
        xclip.stdin.take().unwrap().write_all(b"file:///tmp/otra%20foto.png\r\n").unwrap();
        xclip.wait().unwrap(); // xclip sigue en segundo plano sirviendo la selección
        std::thread::sleep(Duration::from_millis(200));
        let (tx, rx) = mpsc::channel();
        imp::request(&board, &tx);
        let mut got: [Option<String>; 3] = [None, None, None];
        let mut answers = 0;
        pump_until(&mut || {
            while let Ok((i, text)) = rx.try_recv() {
                got[i] = Some(text);
                answers += 1;
            }
            answers == 3
        });
        assert_eq!(imp::decide(&got), Some(FileClipboard { paths: vec!["/tmp/otra foto.png".into()], cut: false }));
    }

    #[test]
    fn the_same_files_in_another_order_are_the_same_clipboard() {
        let a = vec!["/a".to_string(), "/b".to_string()];
        assert!(same_files(&a, &["/b".to_string(), "/a".to_string()]));
        assert!(!same_files(&a, &["/a".to_string()]));
    }
}
