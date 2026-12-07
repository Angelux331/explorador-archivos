//! Copiar y mover con progreso real y cancelación. Cada operación corre en su
//! propio hilo y avisa a la interfaz con los eventos `transfer-progress` y
//! `transfer-done`.

use std::{
    collections::HashMap,
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use crate::{error::AppError, ops::unique_child};

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TransferMode {
    Copy,
    Move,
    /// Extraer de un archivo comprimido (ver `archive.rs`).
    Extract,
    /// Crear un archivo comprimido (ver `archive.rs`).
    Compress,
}

/// Qué hacer cuando en el destino ya hay algo con el mismo nombre.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    /// «Conservar ambos»: el nuevo se llama «nombre (2)».
    KeepBoth,
    /// Reemplaza archivos y combina carpetas, como el Explorador.
    Replace,
    Skip,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferRequest {
    pub sources: Vec<String>,
    pub destination: String,
    pub mode: TransferMode,
    pub conflict: ConflictPolicy,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub job_id: u64,
    pub total_items: u64,
    pub done_items: u64,
    pub total_bytes: u64,
    pub done_bytes: u64,
    pub current: Option<String>,
    /// false mientras se recorre el origen para contar.
    pub counted: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub job_id: u64,
    pub mode: TransferMode,
    pub destination: String,
    /// Rutas finales de los elementos de primer nivel, para seleccionarlos.
    pub created: Vec<String>,
    pub skipped: u32,
    pub cancelled: bool,
    pub error: Option<AppError>,
}

/// Registro de operaciones en curso, para poder cancelarlas.
#[derive(Default)]
pub struct Transfers {
    next_id: AtomicU64,
    cancel_flags: Mutex<HashMap<u64, Arc<AtomicBool>>>,
}

impl Transfers {
    pub fn register(&self) -> (u64, Arc<AtomicBool>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let flag = Arc::new(AtomicBool::new(false));
        self.cancel_flags.lock().expect("registro de operaciones").insert(id, flag.clone());
        (id, flag)
    }

    pub fn cancel(&self, id: u64) {
        if let Some(flag) = self.cancel_flags.lock().expect("registro de operaciones").get(&id) {
            flag.store(true, Ordering::Relaxed);
        }
    }

    pub fn finish(&self, id: u64) {
        self.cancel_flags.lock().expect("registro de operaciones").remove(&id);
    }
}

/// Un elemento de primer nivel y el nombre con el que llegará al destino.
#[derive(Debug)]
struct PlannedItem {
    source: PathBuf,
    target: PathBuf,
    /// «Reemplazar»: sobrescribe archivos y combina carpetas que ya existen.
    replace: bool,
}

pub struct Plan {
    items: Vec<PlannedItem>,
    skipped: u32,
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Separa «informe.pdf» en ("informe", Some("pdf")); las carpetas no tienen extensión.
fn split_name(name: &str, is_dir: bool) -> (String, Option<String>) {
    if !is_dir {
        if let Some((stem, ext)) = name.rsplit_once('.') {
            if !stem.is_empty() {
                return (stem.to_string(), Some(ext.to_string()));
            }
        }
    }
    (name.to_string(), None)
}

/// Comprueba la petición y decide el nombre final de cada elemento.
pub fn plan(request: &TransferRequest) -> Result<Plan, AppError> {
    if matches!(request.mode, TransferMode::Extract | TransferMode::Compress) {
        return Err(AppError::Io("Extraer y comprimir tienen sus propias órdenes.".into()));
    }
    let destination = PathBuf::from(&request.destination);
    if !destination.is_absolute() {
        return Err(AppError::InvalidPath(request.destination.clone()));
    }
    let dest_meta = fs::metadata(&destination).map_err(|e| AppError::from_io(e, &destination))?;
    if !dest_meta.is_dir() {
        return Err(AppError::NotADirectory(request.destination.clone()));
    }
    let dest_canonical = dunce::canonicalize(&destination).map_err(|e| AppError::from_io(e, &destination))?;

    let mut items = Vec::new();
    let mut skipped = 0;
    for raw in &request.sources {
        let source = PathBuf::from(raw);
        if !source.is_absolute() || source.parent().is_none() {
            return Err(AppError::InvalidPath(raw.clone()));
        }
        let meta = fs::symlink_metadata(&source).map_err(|e| AppError::from_io(e, &source))?;
        let is_dir = meta.is_dir();
        let name = name_of(&source);

        if is_dir {
            let src_canonical = dunce::canonicalize(&source).map_err(|e| AppError::from_io(e, &source))?;
            if dest_canonical.starts_with(&src_canonical) {
                return Err(AppError::Io(format!(
                    "La carpeta de destino es una subcarpeta de «{name}». No se puede {} una carpeta dentro de sí misma.",
                    if request.mode == TransferMode::Copy { "copiar" } else { "mover" }
                )));
            }
        }

        let same_folder = source.parent().and_then(|p| dunce::canonicalize(p).ok()).as_ref() == Some(&dest_canonical);
        if same_folder {
            if request.mode == TransferMode::Move {
                skipped += 1; // Mover a la misma carpeta no hace nada.
                continue;
            }
            // Pegar en la misma carpeta crea «nombre - copia», como el Explorador.
            let (stem, ext) = split_name(&name, is_dir);
            let target = unique_child(&destination, &format!("{stem} - copia"), ext.as_deref());
            items.push(PlannedItem { source, target, replace: false });
            continue;
        }

        let target = destination.join(&name);
        let exists = fs::symlink_metadata(&target).is_ok();
        if !exists {
            items.push(PlannedItem { source, target, replace: false });
            continue;
        }
        match request.conflict {
            ConflictPolicy::Skip => skipped += 1,
            ConflictPolicy::KeepBoth => {
                let (stem, ext) = split_name(&name, is_dir);
                let target = unique_child(&destination, &stem, ext.as_deref());
                items.push(PlannedItem { source, target, replace: false });
            }
            ConflictPolicy::Replace => items.push(PlannedItem { source, target, replace: true }),
        }
    }
    Ok(Plan { items, skipped })
}

/// Nombres que ya existen en el destino (sin contar pegar en la misma carpeta),
/// para preguntar al usuario antes de empezar.
pub fn conflicts(sources: &[String], destination: &str) -> Result<Vec<String>, AppError> {
    let destination = PathBuf::from(destination);
    let dest_canonical = dunce::canonicalize(&destination).map_err(|e| AppError::from_io(e, &destination))?;
    let mut names = Vec::new();
    for source in sources {
        // Lo que viene de dentro de un comprimido se llama como su último tramo interior.
        let name = if source.starts_with(crate::archive::PREFIX) {
            let (_, inner) = crate::archive::parse_location(source)?;
            inner.rsplit('/').next().unwrap_or_default().to_string()
        } else {
            let path = PathBuf::from(source);
            if path.parent().and_then(|p| dunce::canonicalize(p).ok()).as_ref() == Some(&dest_canonical) {
                continue; // Pegar en la misma carpeta crea «nombre - copia».
            }
            name_of(&path)
        };
        if !name.is_empty() && fs::symlink_metadata(destination.join(&name)).is_ok() {
            names.push(name);
        }
    }
    Ok(names)
}

/// Estado compartido de una operación en marcha.
pub struct Job<'a> {
    pub progress: Progress,
    cancel: &'a AtomicBool,
    report: &'a mut dyn FnMut(&Progress),
    last_report: Instant,
}

const REPORT_EVERY: Duration = Duration::from_millis(100);
const CHUNK: usize = 1024 * 1024;

impl<'a> Job<'a> {
    pub fn new(job_id: u64, cancel: &'a AtomicBool, report: &'a mut dyn FnMut(&Progress)) -> Self {
        Self {
            progress: Progress { job_id, ..Progress::default() },
            cancel,
            report,
            last_report: Instant::now() - REPORT_EVERY,
        }
    }

    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub(crate) fn tick(&mut self, force: bool) {
        if force || self.last_report.elapsed() >= REPORT_EVERY {
            self.last_report = Instant::now();
            (self.report)(&self.progress);
        }
    }
}

#[derive(Debug)]
pub(crate) enum Stop {
    Cancelled,
    Failed(AppError),
}

impl From<AppError> for Stop {
    fn from(e: AppError) -> Self {
        Stop::Failed(e)
    }
}

pub(crate) fn io_at(path: &Path) -> impl FnOnce(io::Error) -> Stop + '_ {
    move |e| Stop::Failed(AppError::from_io(e, path))
}

/// Cuenta elementos y bytes sin seguir enlaces simbólicos.
pub(crate) fn count(path: &Path, job: &mut Job) -> Result<(), Stop> {
    if job.cancelled() {
        return Err(Stop::Cancelled);
    }
    let meta = fs::symlink_metadata(path).map_err(io_at(path))?;
    job.progress.total_items += 1;
    if meta.is_dir() {
        for entry in fs::read_dir(path).map_err(io_at(path))? {
            let entry = entry.map_err(io_at(path))?;
            count(&entry.path(), job)?;
        }
    } else if meta.is_file() {
        job.progress.total_bytes += meta.len();
    }
    Ok(())
}

fn copy_file(source: &Path, target: &Path, replace: bool, job: &mut Job) -> Result<(), Stop> {
    let meta = fs::metadata(source).map_err(io_at(source))?;
    let mut reader = File::open(source).map_err(io_at(source))?;
    let mut options = OpenOptions::new();
    options.write(true);
    if replace {
        options.create(true).truncate(true);
    } else {
        options.create_new(true);
    }
    let mut writer = options.open(target).map_err(io_at(target))?;

    let mut buffer = vec![0u8; CHUNK];
    loop {
        if job.cancelled() {
            drop(writer);
            let _ = fs::remove_file(target); // No dejar un archivo a medias.
            return Err(Stop::Cancelled);
        }
        let read = reader.read(&mut buffer).map_err(io_at(source))?;
        if read == 0 {
            break;
        }
        writer.write_all(&buffer[..read]).map_err(io_at(target))?;
        job.progress.done_bytes += read as u64;
        job.tick(false);
    }
    writer.flush().map_err(io_at(target))?;

    // Conserva permisos y fecha de modificación, como el Explorador.
    let _ = fs::set_permissions(target, meta.permissions());
    if let Ok(modified) = meta.modified() {
        let _ = writer.set_times(FileTimes::new().set_modified(modified));
    }
    Ok(())
}

#[cfg(unix)]
fn copy_symlink(source: &Path, target: &Path, replace: bool) -> Result<(), Stop> {
    let link = fs::read_link(source).map_err(io_at(source))?;
    if replace && fs::symlink_metadata(target).is_ok() {
        fs::remove_file(target).map_err(io_at(target))?;
    }
    std::os::unix::fs::symlink(link, target).map_err(io_at(target))
}

fn copy_tree(source: &Path, target: &Path, replace: bool, job: &mut Job) -> Result<(), Stop> {
    if job.cancelled() {
        return Err(Stop::Cancelled);
    }
    let meta = fs::symlink_metadata(source).map_err(io_at(source))?;
    job.progress.current = Some(name_of(source));

    if meta.is_dir() {
        match fs::create_dir(target) {
            Ok(()) => {}
            Err(e) if replace && e.kind() == io::ErrorKind::AlreadyExists && target.is_dir() => {}
            Err(e) => return Err(io_at(target)(e)),
        }
        for entry in fs::read_dir(source).map_err(io_at(source))? {
            let entry = entry.map_err(io_at(source))?;
            copy_tree(&entry.path(), &target.join(entry.file_name()), replace, job)?;
        }
        let _ = fs::set_permissions(target, meta.permissions());
    } else if meta.file_type().is_symlink() {
        #[cfg(unix)]
        copy_symlink(source, target, replace)?;
        #[cfg(not(unix))]
        copy_file(source, target, replace, job)?;
    } else {
        copy_file(source, target, replace, job)?;
    }
    job.progress.done_items += 1;
    job.tick(false);
    Ok(())
}

fn remove_any(path: &Path) -> Result<(), Stop> {
    let meta = fs::symlink_metadata(path).map_err(io_at(path))?;
    let result = if meta.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
    result.map_err(io_at(path))
}

fn move_item(item: &PlannedItem, item_count: u64, job: &mut Job) -> Result<(), Stop> {
    job.progress.current = Some(name_of(&item.source));
    let source_is_dir = fs::symlink_metadata(&item.source).map_err(io_at(&item.source))?.is_dir();
    let existing = fs::symlink_metadata(&item.target).ok();
    let merging = item.replace && source_is_dir && existing.as_ref().is_some_and(|m| m.is_dir());
    if !merging {
        // Si sustituye a un archivo (no a una carpeta), se retira primero.
        if item.replace && existing.as_ref().is_some_and(|m| !m.is_dir()) {
            fs::remove_file(&item.target).map_err(io_at(&item.target))?;
        }
        // Misma unidad: renombrar es instantáneo.
        match fs::rename(&item.source, &item.target) {
            Ok(()) => {
                job.progress.done_items += item_count;
                job.tick(false);
                return Ok(());
            }
            Err(e) if e.kind() == io::ErrorKind::CrossesDevices || e.kind() == io::ErrorKind::DirectoryNotEmpty => {}
            Err(e) => return Err(io_at(&item.source)(e)),
        }
    }
    // Otra unidad, o combinar carpetas: copiar y, solo si todo salió bien, borrar el origen.
    copy_tree(&item.source, &item.target, item.replace, job)?;
    remove_any(&item.source)
}

/// Ejecuta el plan. Devuelve el resultado listo para enviar a la interfaz.
pub fn run(plan: Plan, mode: TransferMode, destination: String, job: &mut Job) -> Outcome {
    let mut created = Vec::new();
    let mut outcome = Outcome {
        job_id: job.progress.job_id,
        mode,
        destination,
        created: Vec::new(),
        skipped: plan.skipped,
        cancelled: false,
        error: None,
    };

    let result: Result<(), Stop> = (|| {
        let mut sizes = Vec::with_capacity(plan.items.len());
        for item in &plan.items {
            let before = job.progress.total_items;
            count(&item.source, job)?;
            sizes.push(job.progress.total_items - before);
        }
        job.progress.counted = true;
        job.tick(true);

        for (item, items_in_it) in plan.items.iter().zip(sizes) {
            match mode {
                TransferMode::Move => move_item(item, items_in_it, job)?,
                _ => copy_tree(&item.source, &item.target, item.replace, job)?,
            }
            created.push(item.target.to_string_lossy().into_owned());
        }
        Ok(())
    })();

    job.progress.current = None;
    job.tick(true);
    outcome.created = created;
    match result {
        Ok(()) => {}
        Err(Stop::Cancelled) => outcome.cancelled = true,
        Err(Stop::Failed(e)) => outcome.error = Some(e),
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;

    fn request(sources: &[&Path], destination: &Path, mode: TransferMode, conflict: ConflictPolicy) -> TransferRequest {
        TransferRequest {
            sources: sources.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
            destination: destination.to_string_lossy().into_owned(),
            mode,
            conflict,
        }
    }

    fn execute(req: TransferRequest) -> (Outcome, Vec<Progress>) {
        let flag = AtomicBool::new(false);
        let mut seen = Vec::new();
        let mut report = |p: &Progress| seen.push(p.clone());
        let plan = plan(&req).expect("plan válido");
        let outcome = {
            let mut job = Job::new(1, &flag, &mut report);
            run(plan, req.mode, req.destination.clone(), &mut job)
        };
        (outcome, seen)
    }

    fn tree(root: &Path) {
        fs::create_dir_all(root.join("origen/sub")).unwrap();
        fs::write(root.join("origen/a.txt"), b"hola").unwrap();
        fs::write(root.join("origen/sub/b.bin"), vec![7u8; 3000]).unwrap();
        fs::create_dir(root.join("destino")).unwrap();
    }

    #[test]
    fn copies_a_tree_with_progress() {
        let tmp = TempDir::new("copia");
        tree(&tmp.0);
        let (outcome, progress) =
            execute(request(&[&tmp.0.join("origen")], &tmp.0.join("destino"), TransferMode::Copy, ConflictPolicy::KeepBoth));
        assert!(outcome.error.is_none() && !outcome.cancelled);
        assert_eq!(fs::read(tmp.0.join("destino/origen/sub/b.bin")).unwrap().len(), 3000);
        assert!(tmp.0.join("origen/a.txt").exists(), "copiar no toca el origen");
        let last = progress.last().unwrap();
        assert_eq!(last.total_items, 4);
        assert_eq!(last.done_items, 4);
        assert_eq!(last.done_bytes, 3004);
        assert_eq!(outcome.created, [tmp.0.join("destino").join("origen").to_string_lossy()]);
    }

    #[test]
    fn paste_in_same_folder_creates_a_copy() {
        let tmp = TempDir::new("misma");
        fs::write(tmp.0.join("nota.txt"), b"x").unwrap();
        let file = tmp.0.join("nota.txt");
        let (first, _) = execute(request(&[&file], &tmp.0, TransferMode::Copy, ConflictPolicy::KeepBoth));
        let (second, _) = execute(request(&[&file], &tmp.0, TransferMode::Copy, ConflictPolicy::KeepBoth));
        assert!(first.created[0].ends_with("nota - copia.txt"));
        assert!(second.created[0].ends_with("nota - copia (2).txt"));
    }

    #[test]
    fn moves_and_resolves_conflicts() {
        let tmp = TempDir::new("mover");
        tree(&tmp.0);
        fs::write(tmp.0.join("destino/a.txt"), b"viejo").unwrap();
        let source = tmp.0.join("origen/a.txt");

        let (skip, _) = execute(request(&[&source], &tmp.0.join("destino"), TransferMode::Move, ConflictPolicy::Skip));
        assert_eq!(skip.skipped, 1);
        assert!(source.exists());

        let (keep, _) = execute(request(&[&source], &tmp.0.join("destino"), TransferMode::Copy, ConflictPolicy::KeepBoth));
        assert!(keep.created[0].ends_with("a (2).txt"));

        let (replace, _) = execute(request(&[&source], &tmp.0.join("destino"), TransferMode::Move, ConflictPolicy::Replace));
        assert!(replace.error.is_none());
        assert!(!source.exists());
        assert_eq!(fs::read(tmp.0.join("destino/a.txt")).unwrap(), b"hola");
    }

    #[test]
    fn copy_replace_overwrites_files() {
        let tmp = TempDir::new("sobrescribir");
        tree(&tmp.0);
        fs::write(tmp.0.join("destino/a.txt"), b"viejo y largo").unwrap();
        let (outcome, _) =
            execute(request(&[&tmp.0.join("origen/a.txt")], &tmp.0.join("destino"), TransferMode::Copy, ConflictPolicy::Replace));
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert_eq!(fs::read(tmp.0.join("destino/a.txt")).unwrap(), b"hola");
    }

    #[test]
    fn replace_merges_folders() {
        let tmp = TempDir::new("combinar");
        tree(&tmp.0);
        fs::create_dir_all(tmp.0.join("destino/origen")).unwrap();
        fs::write(tmp.0.join("destino/origen/propio.txt"), b"se queda").unwrap();
        let (outcome, _) =
            execute(request(&[&tmp.0.join("origen")], &tmp.0.join("destino"), TransferMode::Move, ConflictPolicy::Replace));
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert!(tmp.0.join("destino/origen/propio.txt").exists());
        assert!(tmp.0.join("destino/origen/sub/b.bin").exists());
        assert!(!tmp.0.join("origen").exists());
    }

    #[test]
    fn refuses_copying_a_folder_into_itself() {
        let tmp = TempDir::new("dentro");
        tree(&tmp.0);
        let req = request(&[&tmp.0.join("origen")], &tmp.0.join("origen/sub"), TransferMode::Copy, ConflictPolicy::KeepBoth);
        assert!(plan(&req).is_err());
    }

    #[test]
    fn cancel_stops_and_leaves_no_partial_file() {
        let tmp = TempDir::new("cancelar");
        tree(&tmp.0);
        let req = request(&[&tmp.0.join("origen")], &tmp.0.join("destino"), TransferMode::Copy, ConflictPolicy::KeepBoth);
        let flag = AtomicBool::new(true);
        let mut report = |_: &Progress| {};
        let mut job = Job::new(2, &flag, &mut report);
        let outcome = run(plan(&req).unwrap(), TransferMode::Copy, req.destination.clone(), &mut job);
        assert!(outcome.cancelled);
        assert!(!tmp.0.join("destino/origen/a.txt").exists());
    }

    #[test]
    fn conflicts_understand_archive_locations() {
        let tmp = TempDir::new("conflictos-comprimido");
        fs::write(tmp.0.join("nota.txt"), b"").unwrap();
        let zip = std::env::temp_dir().join("x.zip").display().to_string();
        let sources = [format!("archive:{zip}::nota.txt"), format!("archive:{zip}::dir/otra.txt")];
        assert_eq!(conflicts(&sources, &tmp.0.to_string_lossy()).unwrap(), ["nota.txt"]);
    }

    #[test]
    fn conflicts_lists_existing_names_only() {
        let tmp = TempDir::new("conflictos");
        tree(&tmp.0);
        fs::write(tmp.0.join("destino/a.txt"), b"").unwrap();
        let sources = [tmp.0.join("origen/a.txt"), tmp.0.join("origen/sub")].map(|p| p.to_string_lossy().into_owned());
        let found = conflicts(&sources, &tmp.0.join("destino").to_string_lossy()).unwrap();
        assert_eq!(found, ["a.txt"]);
    }
}
