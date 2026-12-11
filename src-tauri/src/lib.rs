mod apps;
mod archive;
mod clipboard;
mod commands;
mod error;
mod images;
mod listing;
mod ops;
mod paths;
mod places;
mod props;
mod sniff;
mod system;
mod terminal;
mod thumbs;
mod pe_icon;
mod transfer;
mod viewer;
mod watcher;
mod dragdrop;
#[cfg(windows)]
mod win;
mod xdg;

use tauri::Manager;

/// Windows: la barra de tareas usa el icono «grande» de la ventana y, si no lo
/// hay, el del ejecutable guardado en la caché de iconos (que puede ser uno
/// antiguo). Se le da el del propio ejecutable para que siempre sea el actual.
#[cfg(windows)]
fn set_taskbar_icon(window: &tauri::WebviewWindow) {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::{
            Shell::ExtractIconExW,
            WindowsAndMessaging::{HICON, ICON_BIG, SendMessageW, WM_SETICON},
        },
    };
    let Ok(exe) = std::env::current_exe() else { return };
    let path: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut large = HICON::default();
    let count = unsafe { ExtractIconExW(windows::core::PCWSTR(path.as_ptr()), 0, Some(&mut large), None, 1) };
    if count == 0 || large.is_invalid() {
        return;
    }
    if let Ok(h) = window.hwnd() {
        unsafe {
            SendMessageW(HWND(h.0 as _), WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(large.0 as isize)));
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        // Tamaño, posición y maximizado se guardan al cerrar y se restauran al abrir.
        // La visibilidad no: la ventana la muestra la interfaz cuando está pintada.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(
                    tauri_plugin_window_state::StateFlags::all()
                        - tauri_plugin_window_state::StateFlags::VISIBLE
                        - tauri_plugin_window_state::StateFlags::DECORATIONS,
                )
                .build(),
        )
        .manage(transfer::Transfers::default())
        .manage(archive::ArchiveCache::default())
        .manage(watcher::FolderWatcher::default())
        .setup(|app| {
            let cache_root = app.path().app_cache_dir()?;
            app.manage(thumbs::ThumbCache::new(cache_root.join("thumbnails")));
            app.manage(commands::OpenedFromArchives(cache_root.join("abiertos")));
            // La interfaz muestra la ventana cuando ya está pintada; si por lo que
            // sea no llegara a hacerlo, se muestra igualmente a los 3 segundos.
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                set_taskbar_icon(&window);
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    if !window.is_visible().unwrap_or(true) {
                        let _ = window.show();
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::platform_info,
            commands::system_accent,
            commands::list_dir,
            commands::watch_folder,
            dragdrop::start_drag,
            dragdrop::drop_mode,
            commands::resolve_path,
            commands::known_folders,
            commands::list_drives,
            commands::open_item,
            commands::create_folder,
            commands::create_text_file,
            commands::rename_item,
            commands::trash_items,
            commands::delete_items,
            commands::check_conflicts,
            commands::start_transfer,
            commands::cancel_transfer,
            commands::thumbnail,
            commands::folder_preview,
            commands::list_archive,
            commands::start_extract,
            commands::open_archive_item,
            commands::capabilities,
            commands::open_with_apps,
            commands::open_with,
            commands::open_with_dialog,
            commands::share_items,
            commands::set_wallpaper,
            commands::rotate_images,
            commands::item_properties,
            commands::native_properties,
            commands::write_file_clipboard,
            commands::read_file_clipboard,
            commands::clear_file_clipboard_if,
            commands::start_compress,
            commands::all_apps,
            commands::set_default_app,
            commands::compress_with_app,
            commands::open_with_program,
            commands::open_terminal,
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar el explorador");
}
