//! Comandos que el frontend invoca. Toda la E/S de disco corre en el pool de
//! tareas bloqueantes para no congelar la interfaz.

use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::{
    apps::{self, AppInfo},
    archive::{self, ArchiveCache, CompressRequest, ExtractRequest},
    images,
    props::{self, Properties},
    system::{self, Capabilities},
    error::AppError,
    listing::{self, DirListing},
    ops,
    paths::{self, ResolvedPath},
    places::{self, Drive, KnownFolder},
    thumbs::{self, ThumbCache},
    transfer::{self, Job, Progress, TransferRequest, Transfers},
};

async fn blocking<T, F>(task: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, AppError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|e| AppError::Io(format!("La tarea en segundo plano falló: {e}")))?
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformInfo {
    /// "windows", "linux" o "macos".
    pub os: &'static str,
    pub separator: &'static str,
}

/// Color de acento del sistema (Windows o el escritorio de Linux), o None.
#[tauri::command]
pub async fn system_accent() -> Result<Option<String>, AppError> {
    blocking(|| Ok(system::accent_color())).await
}

#[tauri::command]
pub fn platform_info() -> PlatformInfo {
    PlatformInfo { os: std::env::consts::OS, separator: MAIN_SEPARATOR_STR }
}

#[tauri::command]
pub async fn list_dir(path: String) -> Result<DirListing, AppError> {
    blocking(move || listing::list_dir(Path::new(&path))).await
}

/// Vigila la carpeta abierta (o deja de vigilar con `None`). Cuando otra app
/// cambia algo dentro, avisa con `folder-changed`; si la propia carpeta
/// desaparece, con `folder-gone`. Los dos llevan la ruta tal como llegó.
#[tauri::command]
pub fn watch_folder(app: AppHandle, path: Option<String>) -> Result<(), AppError> {
    let watcher = app.state::<crate::watcher::FolderWatcher>();
    let Some(path) = path else { return watcher.watch(None, |_| {}) };
    let target = PathBuf::from(&path);
    if !target.is_absolute() {
        return Err(AppError::InvalidPath(path));
    }
    let handle = app.clone();
    watcher.watch(Some(&target), move |change| {
        let event = match change {
            crate::watcher::Change::Changed => "folder-changed",
            crate::watcher::Change::Gone => "folder-gone",
        };
        let _ = handle.emit(event, &path);
    })
}

#[tauri::command]
pub async fn resolve_path(input: String) -> Result<ResolvedPath, AppError> {
    blocking(move || paths::resolve(&input)).await
}

#[tauri::command]
pub async fn known_folders() -> Result<Vec<KnownFolder>, AppError> {
    blocking(|| Ok(places::known_folders())).await
}

#[tauri::command]
pub async fn list_drives() -> Result<Vec<Drive>, AppError> {
    blocking(places::drives).await
}

/// Abre un archivo con la aplicación predeterminada del sistema
/// (ShellExecute en Windows, xdg-open en Linux).
#[tauri::command]
pub async fn open_item(app: AppHandle, path: String, sort: Option<OpenSort>) -> Result<(), AppError> {
    let target = PathBuf::from(&path);
    if !target.is_absolute() {
        return Err(AppError::InvalidPath(path));
    }
    blocking(move || {
        std::fs::metadata(&target).map_err(|e| AppError::from_io(e, &target))?;
        // Fotos y vídeos: si la aplicación predeterminada es el Visor de fotos,
        // se le pasa el orden de la vista para que recorra la carpeta igual.
        let sort = sort.unwrap_or_default();
        if crate::viewer::launch(&target, &sort.key, &sort.direction)? {
            return Ok(());
        }
        app.opener()
            .open_path(path, None::<String>)
            .map_err(|e| AppError::Io(format!("No se pudo abrir «{}»: {e}", target.display())))
    })
    .await
}

/// El orden de la vista desde la que se abre un archivo.
#[derive(Debug, Default, serde::Deserialize)]
pub struct OpenSort {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub direction: String,
}

// --- operaciones con archivos ------------------------------------------------

#[tauri::command]
pub async fn create_folder(parent: String, name: Option<String>) -> Result<String, AppError> {
    blocking(move || ops::create_folder(Path::new(&parent), name.as_deref())).await
}

#[tauri::command]
pub async fn create_text_file(parent: String, name: Option<String>) -> Result<String, AppError> {
    blocking(move || ops::create_text_file(Path::new(&parent), name.as_deref())).await
}

#[tauri::command]
pub async fn rename_item(path: String, new_name: String) -> Result<String, AppError> {
    blocking(move || ops::rename(Path::new(&path), &new_name)).await
}

#[tauri::command]
pub async fn trash_items(paths: Vec<String>) -> Result<(), AppError> {
    blocking(move || ops::move_to_trash(&paths)).await
}

#[tauri::command]
pub async fn delete_items(paths: Vec<String>) -> Result<(), AppError> {
    blocking(move || ops::delete_permanently(&paths)).await
}

#[tauri::command]
pub async fn check_conflicts(sources: Vec<String>, destination: String) -> Result<Vec<String>, AppError> {
    blocking(move || transfer::conflicts(&sources, &destination)).await
}

/// Empieza a copiar o mover en un hilo propio y devuelve su identificador.
/// El avance llega por los eventos `transfer-progress` y `transfer-done`.
#[tauri::command]
pub async fn start_transfer(app: AppHandle, request: TransferRequest) -> Result<u64, AppError> {
    let (plan, request) = blocking(move || transfer::plan(&request).map(|plan| (plan, request))).await?;
    let (job_id, cancel) = app.state::<Transfers>().register();
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut report = |progress: &Progress| {
            let _ = handle.emit("transfer-progress", progress);
        };
        let outcome = {
            let mut job = Job::new(job_id, &cancel, &mut report);
            transfer::run(plan, request.mode, request.destination.clone(), &mut job)
        };
        handle.state::<Transfers>().finish(job_id);
        let _ = handle.emit("transfer-done", &outcome);
    });
    Ok(job_id)
}

#[tauri::command]
pub fn cancel_transfer(state: State<'_, Transfers>, job_id: u64) {
    state.cancel(job_id);
}

#[tauri::command]
pub async fn thumbnail(app: AppHandle, state: State<'_, ThumbCache>, path: String) -> Result<Option<String>, AppError> {
    let cache = state.0.clone();
    let file = blocking(move || thumbs::thumbnail(Path::new(&path), &cache)).await?;
    if let Some(file) = &file {
        allow_asset(&app, file);
    }
    Ok(file)
}

/// El protocolo asset no deja pasar estos archivos con el comodín `**` de la
/// configuración (en Windows, con la caché en %LOCALAPPDATA%, las miniaturas no
/// se veían): cada archivo que se entrega a la interfaz se permite uno a uno.
fn allow_asset(app: &AppHandle, file: &str) {
    let _ = app.asset_protocol_scope().allow_file(file);
}

fn allow_app_icons(app: &AppHandle, apps: &[AppInfo]) {
    for icon in apps.iter().filter_map(|a| a.icon.as_deref()) {
        allow_asset(app, icon);
    }
}

/// Lo que se asoma por una carpeta en las vistas de iconos (miniaturas o una hoja).
#[tauri::command]
pub async fn folder_preview(app: AppHandle, state: State<'_, ThumbCache>, path: String) -> Result<thumbs::FolderPreview, AppError> {
    let cache = state.0.clone();
    let preview = blocking(move || thumbs::folder_preview(Path::new(&path), &cache)).await?;
    for file in &preview.thumbnails {
        allow_asset(&app, file);
    }
    Ok(preview)
}

// --- archivos comprimidos ------------------------------------------------------

/// Carpeta temporal donde se extraen los archivos que se abren desde un comprimido.
pub struct OpenedFromArchives(pub PathBuf);

#[tauri::command]
pub async fn list_archive(app: AppHandle, location: String) -> Result<DirListing, AppError> {
    blocking(move || archive::list(&location, &app.state::<ArchiveCache>())).await
}

/// Extrae todo o una parte de un comprimido en segundo plano. Usa los mismos
/// eventos de progreso que copiar y mover.
#[tauri::command]
pub async fn start_extract(app: AppHandle, request: ExtractRequest) -> Result<u64, AppError> {
    let handle = app.clone();
    let plan = blocking(move || archive::plan_extract(&request, &handle.state::<ArchiveCache>())).await?;
    let (job_id, cancel) = app.state::<Transfers>().register();
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut report = |progress: &Progress| {
            let _ = handle.emit("transfer-progress", progress);
        };
        let outcome = {
            let mut job = Job::new(job_id, &cancel, &mut report);
            archive::run_extract(plan, &mut job)
        };
        handle.state::<Transfers>().finish(job_id);
        let _ = handle.emit("transfer-done", &outcome);
    });
    Ok(job_id)
}

/// Abre un archivo de dentro de un comprimido con su aplicación predeterminada.
#[tauri::command]
pub async fn open_archive_item(app: AppHandle, location: String) -> Result<(), AppError> {
    blocking(move || {
        let folder = app.state::<OpenedFromArchives>().0.clone();
        let extracted = archive::extract_for_opening(&location, &app.state::<ArchiveCache>(), &folder)?;
        app.opener()
            .open_path(extracted.to_string_lossy().into_owned(), None::<String>)
            .map_err(|e| AppError::Io(format!("No se pudo abrir «{}»: {e}", extracted.display())))
    })
    .await
}

// --- menú contextual: abrir con, compartir, fondo, girar, comprimir, propiedades -----

/// Rutas reales de lo elegido; lo que está dentro de un comprimido se extrae
/// primero a la carpeta temporal (igual que al abrirlo con doble clic).
fn materialize(app: &AppHandle, paths: &[String]) -> Result<Vec<PathBuf>, AppError> {
    paths
        .iter()
        .map(|raw| {
            if raw.starts_with(archive::PREFIX) {
                let folder = app.state::<OpenedFromArchives>().0.clone();
                archive::extract_for_opening(raw, &app.state::<ArchiveCache>(), &folder)
            } else {
                let path = PathBuf::from(raw);
                if !path.is_absolute() {
                    return Err(AppError::InvalidPath(raw.clone()));
                }
                std::fs::symlink_metadata(&path).map_err(|e| AppError::from_io(e, &path))?;
                Ok(path)
            }
        })
        .collect()
}

#[tauri::command]
pub async fn capabilities() -> Result<Capabilities, AppError> {
    blocking(|| Ok(system::capabilities())).await
}

/// Aplicaciones instaladas que pueden abrir todo lo elegido (sin extraer nada).
#[tauri::command]
pub async fn open_with_apps(app: AppHandle, paths: Vec<String>) -> Result<Vec<AppInfo>, AppError> {
    let apps = blocking(move || {
        let names: Vec<PathBuf> = paths
            .iter()
            .map(|raw| match archive::parse_location(raw) {
                Ok((_, inner)) => PathBuf::from(inner),
                Err(_) => PathBuf::from(raw),
            })
            .collect();
        apps::apps_for(&names)
    })
    .await?;
    allow_app_icons(&app, &apps);
    Ok(apps)
}

#[tauri::command]
pub async fn open_with(app: AppHandle, app_id: String, paths: Vec<String>) -> Result<(), AppError> {
    blocking(move || {
        let files = materialize(&app, &paths)?;
        apps::open_with(&app_id, &files)
    })
    .await
}

#[tauri::command]
pub async fn share_items(app: AppHandle, target: String, paths: Vec<String>) -> Result<(), AppError> {
    #[cfg(windows)]
    if target == "windows" {
        return share_with_windows(app, paths).await;
    }
    blocking(move || {
        let files = materialize(&app, &paths)?;
        system::share(&target, &files)
    })
    .await
}

/// Hoja Compartir de Windows: los archivos se preparan en segundo plano y la
/// hoja se abre en el hilo de la ventana, como exige el sistema.
#[cfg(windows)]
async fn share_with_windows(app: AppHandle, paths: Vec<String>) -> Result<(), AppError> {
    let handle = app.clone();
    let (items, title) = blocking(move || {
        let files = materialize(&handle, &paths)?;
        if let Some(dir) = files.iter().find(|p| p.is_dir()) {
            return Err(AppError::Io(format!(
                "«{}» es una carpeta. Para compartir carpetas, comprímelas primero.",
                dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
            )));
        }
        let title = match files.as_slice() {
            [one] => one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
            many => format!("{} archivos", many.len()),
        };
        Ok((crate::win::share_items(&files)?, title))
    })
    .await?;
    // El HWND es un número: así cruza al hilo de la ventana.
    let raw = main_hwnd(&app)?.0 as isize;
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let hwnd = windows::Win32::Foundation::HWND(raw as *mut core::ffi::c_void);
        let _ = tx.send(crate::win::show_share(hwnd, items, title));
    })
    .map_err(|e| AppError::Io(format!("No se pudo abrir Compartir: {e}")))?;
    blocking(move || rx.recv().unwrap_or_else(|_| Err(AppError::Io("No se pudo abrir Compartir.".into())))).await
}

#[cfg(windows)]
fn main_hwnd(app: &AppHandle) -> Result<windows::Win32::Foundation::HWND, AppError> {
    app.get_webview_window("main")
        .and_then(|w| w.hwnd().ok())
        .ok_or_else(|| AppError::Io("No se encuentra la ventana principal.".into()))
}

/// «Elegir otra aplicación…» en Windows: el diálogo del sistema, con todas las
/// aplicaciones y la casilla «Usar siempre». Solo para archivos reales.
#[tauri::command]
pub async fn open_with_dialog(app: AppHandle, path: String) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        let hwnd = main_hwnd(&app).ok();
        // El HWND es un número: se pasa al hilo de trabajo como tal.
        let raw = hwnd.map(|h| h.0 as isize);
        blocking(move || {
            let file = materialize(&app, &[path])?.remove(0);
            let owner = raw.map(|r| windows::Win32::Foundation::HWND(r as *mut core::ffi::c_void));
            crate::win::open_with_dialog(owner, &file)
        })
        .await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, path);
        Err(AppError::Io("Este diálogo solo existe en Windows.".into()))
    }
}

/// Windows: su propia ventana de Propiedades. Se abre desde el hilo de la ventana,
/// que ya tiene COM y bucle de mensajes, para que la hoja viva tras volver.
#[tauri::command]
pub async fn native_properties(app: AppHandle, paths: Vec<String>) -> Result<(), AppError> {
    #[cfg(windows)]
    {
        if paths.iter().any(|p| archive::parse_location(p).is_ok()) {
            return Err(AppError::Io("Lo que hay dentro de un comprimido no tiene Propiedades de Windows.".into()));
        }
        let files: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let raw = main_hwnd(&app).ok().map(|h| h.0 as isize);
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let owner = raw.map(|r| windows::Win32::Foundation::HWND(r as *mut core::ffi::c_void));
            let _ = tx.send(crate::win::show_properties(owner, &files));
        })
        .map_err(|e| AppError::Io(format!("No se pudieron abrir las Propiedades de Windows: {e}")))?;
        blocking(move || rx.recv().unwrap_or_else(|_| Err(AppError::Io("No se pudieron abrir las Propiedades de Windows.".into())))).await
    }
    #[cfg(not(windows))]
    {
        let _ = (app, paths);
        Err(AppError::Io("Esta ventana solo existe en Windows.".into()))
    }
}

/// Copiar o cortar: los archivos van también al portapapeles del sistema, para
/// pegarlos en otras aplicaciones.
#[tauri::command]
pub async fn write_file_clipboard(app: AppHandle, paths: Vec<String>, cut: bool) -> Result<(), AppError> {
    blocking(move || crate::clipboard::write(&app, &paths, cut)).await
}

/// Los archivos del portapapeles del sistema, vengan de esta u otra aplicación.
#[tauri::command]
pub async fn read_file_clipboard(app: AppHandle) -> Result<Option<crate::clipboard::FileClipboard>, AppError> {
    blocking(move || crate::clipboard::read(&app)).await
}

/// Lo cortado ya se pegó: se vacía el portapapeles si aún tiene esos archivos.
#[tauri::command]
pub async fn clear_file_clipboard_if(app: AppHandle, paths: Vec<String>) -> Result<(), AppError> {
    blocking(move || crate::clipboard::clear_if(&app, &paths)).await
}

#[tauri::command]
pub async fn set_wallpaper(path: String) -> Result<(), AppError> {
    blocking(move || system::set_wallpaper(Path::new(&path))).await
}

/// «Abrir en Terminal»: la terminal del sistema, ya situada en esa carpeta.
#[tauri::command]
pub async fn open_terminal(path: String) -> Result<(), AppError> {
    blocking(move || crate::terminal::open_terminal(Path::new(&path))).await
}

#[tauri::command]
pub async fn rotate_images(paths: Vec<String>, clockwise: bool) -> Result<(), AppError> {
    blocking(move || images::rotate(&paths, clockwise)).await
}

#[tauri::command]
pub async fn item_properties(app: AppHandle, paths: Vec<String>) -> Result<Properties, AppError> {
    blocking(move || props::properties(&paths, &app.state::<ArchiveCache>())).await
}

/// Crea un comprimido en segundo plano con los mismos eventos de progreso que copiar.
#[tauri::command]
pub async fn start_compress(app: AppHandle, request: CompressRequest) -> Result<u64, AppError> {
    let plan = blocking(move || archive::plan_compress(&request)).await?;
    let (job_id, cancel) = app.state::<Transfers>().register();
    let handle = app.clone();
    std::thread::spawn(move || {
        let mut report = |progress: &Progress| {
            let _ = handle.emit("transfer-progress", progress);
        };
        let outcome = {
            let mut job = Job::new(job_id, &cancel, &mut report);
            archive::run_compress(plan, &mut job)
        };
        handle.state::<Transfers>().finish(job_id);
        let _ = handle.emit("transfer-done", &outcome);
    });
    Ok(job_id)
}

#[tauri::command]
pub async fn all_apps(app: AppHandle) -> Result<Vec<AppInfo>, AppError> {
    let apps = blocking(apps::all_apps).await?;
    allow_app_icons(&app, &apps);
    Ok(apps)
}

#[tauri::command]
pub async fn set_default_app(app_id: String, path: String) -> Result<(), AppError> {
    blocking(move || {
        // Para un archivo de dentro de un comprimido basta su nombre: el tipo sale de la extensión.
        let sample = match archive::parse_location(&path) {
            Ok((_, inner)) => PathBuf::from(inner),
            Err(_) => PathBuf::from(&path),
        };
        apps::set_default(&app_id, &sample)
    })
    .await
}

/// Abre el diálogo del gestor de archivadores; al cerrarse avisa con
/// `folder-changed` para que la carpeta se actualice y aparezca el comprimido.
#[tauri::command]
pub async fn compress_with_app(app: AppHandle, paths: Vec<String>, destination: String) -> Result<(), AppError> {
    blocking(move || {
        let mut child = system::spawn_file_roller(&paths, &destination)?;
        std::thread::spawn(move || {
            let _ = child.wait();
            let _ = app.emit("folder-changed", destination);
        });
        Ok(())
    })
    .await
}

/// «Buscar otra aplicación en el equipo…»: abre con el programa elegido en el selector.
#[tauri::command]
pub async fn open_with_program(app: AppHandle, program: String, paths: Vec<String>) -> Result<(), AppError> {
    blocking(move || {
        let files = materialize(&app, &paths)?;
        apps::open_with_program(Path::new(&program), &files)
    })
    .await
}
