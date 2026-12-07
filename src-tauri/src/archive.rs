//! Archivos comprimidos ZIP y RAR como carpetas de solo lectura, como en
//! Windows 11: se navega por dentro, se abren archivos sueltos y se extrae
//! todo o una parte con progreso.
//!
//! Una ubicación dentro de un comprimido se escribe
//! `archive:<ruta del comprimido>::<ruta interior>`, con `/` como separador
//! interior y la raíz como cadena vacía.

use std::{
    collections::{BTreeMap, HashMap},
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, BufReader, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Deserialize;

use crate::{
    error::AppError,
    listing::{DirListing, Entry},
    ops::{unique_child, validate_name},
    paths,
    transfer::{self, ConflictPolicy, Job, Outcome, Progress, Stop, TransferMode, io_at},
};

pub const PREFIX: &str = "archive:";
const SEPARATOR: &str = "::";
const CHUNK: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Zip,
    Rar,
}

pub fn kind_of(path: &Path) -> Option<Kind> {
    match path.extension()?.to_string_lossy().to_lowercase().as_str() {
        "zip" | "cbz" => Some(Kind::Zip),
        "rar" | "cbr" => Some(Kind::Rar),
        _ => None,
    }
}

pub fn location(archive: &Path, inner: &str) -> String {
    format!("{PREFIX}{}{SEPARATOR}{inner}", archive.display())
}

/// Ruta interior segura: sin componentes vacíos, `.` ni `..`. Devuelve `None`
/// para rutas que intentan salir de la carpeta de destino («zip slip»).
pub fn normalize(raw: &str) -> Option<String> {
    let mut parts = Vec::new();
    for part in raw.split(['/', '\\']) {
        match part {
            "" | "." => continue,
            ".." => return None,
            p if cfg!(windows) && p.contains(':') => return None,
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

pub fn parse_location(loc: &str) -> Result<(PathBuf, String), AppError> {
    let invalid = || AppError::InvalidPath(loc.to_string());
    let rest = loc.strip_prefix(PREFIX).ok_or_else(invalid)?;
    let mut from = 0;
    while let Some(found) = rest[from..].find(SEPARATOR) {
        let at = from + found;
        let archive = PathBuf::from(&rest[..at]);
        if kind_of(&archive).is_some() && archive.is_absolute() {
            let inner = normalize(&rest[at + SEPARATOR.len()..]).ok_or_else(invalid)?;
            return Ok((archive, inner));
        }
        from = at + SEPARATOR.len();
    }
    Err(invalid())
}

#[derive(Debug, Clone)]
pub struct ArchiveEntry {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<i64>,
    pub encrypted: bool,
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn protected(archive: &Path) -> AppError {
    AppError::Io(format!(
        "«{}» está protegido con contraseña. Los comprimidos cifrados todavía no se pueden abrir.",
        name_of(archive)
    ))
}

fn damaged(archive: &Path, detail: impl std::fmt::Display) -> AppError {
    AppError::Io(format!("No se puede leer «{}»: el archivo comprimido está dañado o no es compatible ({detail}).", name_of(archive)))
}

fn rar_error(archive: &Path, err: unrar::error::UnrarError) -> AppError {
    use unrar::error::Code;
    match err.code {
        Code::MissingPassword | Code::BadPassword => protected(archive),
        _ => damaged(archive, err),
    }
}

/// Fecha MS-DOS (la que guardan ZIP y RAR) a milisegundos Unix, tomada como UTC.
fn civil_to_millis(year: i64, month: i64, day: i64, hour: i64, minute: i64, second: i64) -> Option<i64> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Algoritmo «days from civil» de Howard Hinnant.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000)
}

fn dos_time(value: u32) -> Option<i64> {
    let date = (value >> 16) as i64;
    let time = (value & 0xffff) as i64;
    civil_to_millis(1980 + (date >> 9), (date >> 5) & 0x0f, date & 0x1f, time >> 11, (time >> 5) & 0x3f, (time & 0x1f) * 2)
}

fn read_zip(archive: &Path) -> Result<Vec<ArchiveEntry>, AppError> {
    let file = File::open(archive).map_err(|e| AppError::from_io(e, archive))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|e| damaged(archive, e))?;
    let mut entries = Vec::with_capacity(zip.len());
    for index in 0..zip.len() {
        let file = zip.by_index_raw(index).map_err(|e| damaged(archive, e))?;
        let Ok(raw_name) = file.name() else { continue };
        let Some(path) = normalize(&raw_name).filter(|p| !p.is_empty()) else { continue };
        let modified = file.last_modified().and_then(|t| {
            civil_to_millis(t.year().into(), t.month().into(), t.day().into(), t.hour().into(), t.minute().into(), t.second().into())
        });
        entries.push(ArchiveEntry { path, is_dir: file.is_dir(), size: file.size(), modified, encrypted: file.encrypted() });
    }
    Ok(entries)
}

fn read_rar(archive: &Path) -> Result<Vec<ArchiveEntry>, AppError> {
    let listing = unrar::Archive::new(archive).open_for_listing().map_err(|e| rar_error(archive, e))?;
    let mut entries = Vec::new();
    for header in listing {
        let header = header.map_err(|e| rar_error(archive, e))?;
        let Some(path) = normalize(&header.filename.to_string_lossy()).filter(|p| !p.is_empty()) else { continue };
        entries.push(ArchiveEntry {
            path,
            is_dir: header.is_directory(),
            size: header.unpacked_size,
            modified: dos_time(header.file_time),
            encrypted: header.is_encrypted(),
        });
    }
    Ok(entries)
}

pub fn read_entries(archive: &Path) -> Result<Vec<ArchiveEntry>, AppError> {
    let meta = fs::metadata(archive).map_err(|e| AppError::from_io(e, archive))?;
    if !meta.is_file() {
        return Err(AppError::InvalidPath(archive.display().to_string()));
    }
    match kind_of(archive) {
        Some(Kind::Zip) => read_zip(archive),
        Some(Kind::Rar) => read_rar(archive),
        None => Err(AppError::InvalidPath(archive.display().to_string())),
    }
}

/// Índices de los últimos comprimidos abiertos, para navegar por dentro sin
/// releerlos en cada clic. Se invalidan si cambia la fecha del archivo.
#[derive(Default)]
pub struct ArchiveCache(Mutex<Vec<(PathBuf, SystemTime, Arc<Vec<ArchiveEntry>>)>>);

const CACHE_SLOTS: usize = 4;

impl ArchiveCache {
    pub fn entries(&self, archive: &Path) -> Result<Arc<Vec<ArchiveEntry>>, AppError> {
        let modified = fs::metadata(archive)
            .and_then(|m| m.modified())
            .map_err(|e| AppError::from_io(e, archive))?;
        if let Some((_, _, found)) = self
            .0
            .lock()
            .expect("caché de comprimidos")
            .iter()
            .find(|(p, t, _)| p == archive && *t == modified)
        {
            return Ok(found.clone());
        }
        let entries = Arc::new(read_entries(archive)?);
        let mut slots = self.0.lock().expect("caché de comprimidos");
        slots.retain(|(p, _, _)| p != archive);
        slots.insert(0, (archive.to_path_buf(), modified, entries.clone()));
        slots.truncate(CACHE_SLOTS);
        Ok(entries)
    }
}

fn extension(name: &str) -> Option<String> {
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase())
}

/// Contenido de una carpeta dentro de un comprimido.
pub fn list(loc: &str, cache: &ArchiveCache) -> Result<DirListing, AppError> {
    let (archive, inner) = parse_location(loc)?;
    let all = cache.entries(&archive)?;
    let prefix = if inner.is_empty() { String::new() } else { format!("{inner}/") };

    let mut children: BTreeMap<String, Entry> = BTreeMap::new();
    for item in all.iter() {
        let Some(rest) = item.path.strip_prefix(&prefix) else { continue };
        if rest.is_empty() {
            continue;
        }
        let (name, deeper) = match rest.split_once('/') {
            Some((first, _)) => (first, true),
            None => (rest, false),
        };
        let child = children.entry(name.to_string()).or_insert_with(|| Entry {
            name: name.to_string(),
            path: location(&archive, &format!("{prefix}{name}")),
            is_dir: true,
            is_symlink: false,
            size: None,
            modified: None,
            created: None,
            accessed: None,
            extension: None,
            hidden: name.starts_with('.'),
            readonly: true,
        });
        // Las carpetas pueden no tener entrada propia: se deducen de las rutas.
        if deeper {
            child.is_dir = true;
            child.size = None;
            child.extension = None;
        } else if item.is_dir {
            child.modified = item.modified;
        } else if child.size.is_some() || child.modified.is_none() {
            child.is_dir = false;
            child.size = Some(item.size);
            child.modified = item.modified;
            child.extension = extension(name);
        }
    }

    if !inner.is_empty() && children.is_empty() && !all.iter().any(|e| e.path == inner && e.is_dir) {
        return Err(AppError::NotFound(format!("{}/{inner}", archive.display())));
    }

    // Migas de pan: la ruta real hasta el comprimido y, después, las carpetas interiores.
    let mut segments = paths::segments(&archive);
    if let Some(last) = segments.last_mut() {
        last.path = location(&archive, "");
    }
    let mut walked = String::new();
    for part in inner.split('/').filter(|p| !p.is_empty()) {
        walked = if walked.is_empty() { part.to_string() } else { format!("{walked}/{part}") };
        segments.push(paths::PathSegment { name: part.to_string(), path: location(&archive, &walked) });
    }

    let parent = if inner.is_empty() {
        archive.parent().map(|p| p.to_string_lossy().into_owned())
    } else {
        Some(location(&archive, inner.rsplit_once('/').map(|(p, _)| p).unwrap_or("")))
    };

    Ok(DirListing { path: loc.to_string(), parent, segments, entries: children.into_values().collect(), unreadable: 0 })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractRequest {
    /// Ruta del archivo comprimido.
    pub archive: String,
    /// Ubicaciones `archive:` de lo elegido; sin ellas se extrae todo.
    pub items: Option<Vec<String>>,
    /// Al extraer todo: carpeta donde se crea la carpeta nueva con el nombre del
    /// comprimido (sin ella, junto al comprimido). Al extraer elementos: destino directo.
    pub destination: Option<String>,
    pub conflict: ConflictPolicy,
}

pub struct ExtractPlan {
    archive: PathBuf,
    kind: Kind,
    /// Ruta interior de cada archivo a extraer → destino y si puede sobrescribir.
    files: HashMap<String, (PathBuf, bool)>,
    dirs: Vec<PathBuf>,
    total_bytes: u64,
    created: Vec<PathBuf>,
    skipped: u32,
    /// Carpeta donde aparece el resultado (para seleccionarlo al terminar).
    destination: PathBuf,
}

fn split_stem(name: &str, is_dir: bool) -> (String, Option<String>) {
    if !is_dir {
        if let Some((stem, ext)) = name.rsplit_once('.') {
            if !stem.is_empty() {
                return (stem.to_string(), Some(ext.to_string()));
            }
        }
    }
    (name.to_string(), None)
}

pub fn plan_extract(request: &ExtractRequest, cache: &ArchiveCache) -> Result<ExtractPlan, AppError> {
    let archive = PathBuf::from(&request.archive);
    let kind = kind_of(&archive).ok_or_else(|| AppError::InvalidPath(request.archive.clone()))?;
    let all = cache.entries(&archive)?;

    // Cada «raíz» es lo que el usuario eligió: ruta interior, destino y si reemplaza.
    let mut roots: Vec<(String, PathBuf, bool)> = Vec::new();
    let mut created = Vec::new();
    let mut skipped = 0;
    let destination;
    match &request.items {
        None => {
            let parent = match &request.destination {
                Some(dest) => {
                    let dest = PathBuf::from(dest);
                    let meta = fs::metadata(&dest).map_err(|e| AppError::from_io(e, &dest))?;
                    if !meta.is_dir() {
                        return Err(AppError::NotADirectory(dest.display().to_string()));
                    }
                    dest
                }
                None => archive.parent().ok_or_else(|| AppError::InvalidPath(request.archive.clone()))?.to_path_buf(),
            };
            let stem = archive.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Extraído".into());
            let target = unique_child(&parent, &stem, None);
            destination = parent.clone();
            created.push(target.clone());
            roots.push((String::new(), target, false));
        }
        Some(items) => {
            let dest = PathBuf::from(request.destination.as_deref().ok_or_else(|| AppError::InvalidPath(String::new()))?);
            let meta = fs::metadata(&dest).map_err(|e| AppError::from_io(e, &dest))?;
            if !meta.is_dir() {
                return Err(AppError::NotADirectory(dest.display().to_string()));
            }
            for item in items {
                let (from, inner) = parse_location(item)?;
                if from != archive || inner.is_empty() {
                    return Err(AppError::InvalidPath(item.clone()));
                }
                let name = inner.rsplit('/').next().unwrap_or(&inner).to_string();
                let is_dir = all.iter().any(|e| e.path.starts_with(&format!("{inner}/")) || (e.path == inner && e.is_dir));
                let natural = dest.join(&name);
                let exists = fs::symlink_metadata(&natural).is_ok();
                let (target, replace) = match (exists, request.conflict) {
                    (false, _) => (natural, false),
                    (true, ConflictPolicy::Skip) => {
                        skipped += 1;
                        continue;
                    }
                    (true, ConflictPolicy::KeepBoth) => {
                        let (stem, ext) = split_stem(&name, is_dir);
                        (unique_child(&dest, &stem, ext.as_deref()), false)
                    }
                    (true, ConflictPolicy::Replace) => (natural, true),
                };
                created.push(target.clone());
                roots.push((inner, target, replace));
            }
            destination = dest;
        }
    }

    let mut files = HashMap::new();
    let mut dirs = Vec::new();
    let mut total_bytes = 0;
    for (root, target_root, replace) in &roots {
        if root.is_empty() {
            dirs.push(target_root.clone());
        }
        let nested = format!("{root}/");
        for entry in all.iter() {
            let relative = if root.is_empty() {
                entry.path.as_str()
            } else if entry.path == *root {
                ""
            } else if let Some(rest) = entry.path.strip_prefix(&nested) {
                rest
            } else {
                continue;
            };
            let target = if relative.is_empty() { target_root.clone() } else { target_root.join(relative) };
            if entry.is_dir {
                dirs.push(target);
            } else {
                if entry.encrypted {
                    return Err(protected(&archive));
                }
                total_bytes += entry.size;
                files.insert(entry.path.clone(), (target, *replace));
            }
        }
    }
    Ok(ExtractPlan { archive, kind, files, dirs, total_bytes, created, skipped, destination })
}

fn prepare_target(target: &Path, replace: bool) -> Result<(), Stop> {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(io_at(parent))?;
    }
    if fs::symlink_metadata(target).is_ok() {
        if replace {
            fs::remove_file(target).map_err(io_at(target))?;
        } else {
            return Err(Stop::Failed(AppError::AlreadyExists(name_of(target))));
        }
    }
    Ok(())
}

fn extract_zip(plan: &ExtractPlan, job: &mut Job) -> Result<(), Stop> {
    let file = File::open(&plan.archive).map_err(io_at(&plan.archive))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|e| Stop::Failed(damaged(&plan.archive, e)))?;
    let mut buffer = vec![0u8; CHUNK];
    for index in 0..zip.len() {
        if job.cancelled() {
            return Err(Stop::Cancelled);
        }
        let name = {
            let raw = zip.by_index_raw(index).map_err(|e| Stop::Failed(damaged(&plan.archive, e)))?;
            raw.name().ok().and_then(|n| normalize(&n))
        };
        let Some((target, replace)) = name.and_then(|n| plan.files.get(&n)) else { continue };
        prepare_target(target, *replace)?;
        let mut source = zip.by_index(index).map_err(|e| Stop::Failed(damaged(&plan.archive, e)))?;
        job.progress.current = Some(name_of(target));
        let modified = source.last_modified().and_then(|t| {
            civil_to_millis(t.year().into(), t.month().into(), t.day().into(), t.hour().into(), t.minute().into(), t.second().into())
        });
        let mut writer = OpenOptions::new().write(true).create_new(true).open(target).map_err(io_at(target))?;
        loop {
            if job.cancelled() {
                drop(writer);
                let _ = fs::remove_file(target);
                return Err(Stop::Cancelled);
            }
            let read = source.read(&mut buffer).map_err(|e| Stop::Failed(damaged(&plan.archive, e)))?;
            if read == 0 {
                break;
            }
            writer.write_all(&buffer[..read]).map_err(io_at(target))?;
            job.progress.done_bytes += read as u64;
            job.tick(false);
        }
        if let Some(ms) = modified.filter(|ms| *ms >= 0) {
            let _ = writer.set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_millis(ms as u64)));
        }
        job.progress.done_items += 1;
        job.tick(false);
    }
    Ok(())
}

fn extract_rar(plan: &ExtractPlan, job: &mut Job) -> Result<(), Stop> {
    let fail = |e| Stop::Failed(rar_error(&plan.archive, e));
    let mut archive = unrar::Archive::new(&plan.archive).open_for_processing().map_err(fail)?;
    while let Some(header) = archive.read_header().map_err(fail)? {
        if job.cancelled() {
            return Err(Stop::Cancelled);
        }
        let entry = header.entry();
        let wanted = normalize(&entry.filename.to_string_lossy()).and_then(|n| plan.files.get(&n).cloned());
        let size = entry.unpacked_size;
        let is_file = entry.is_file();
        archive = match wanted {
            Some((target, replace)) if is_file => {
                prepare_target(&target, replace)?;
                job.progress.current = Some(name_of(&target));
                job.tick(false);
                let next = header.extract_to(&target).map_err(fail)?;
                job.progress.done_bytes += size;
                job.progress.done_items += 1;
                job.tick(false);
                next
            }
            _ => header.skip().map_err(fail)?,
        };
    }
    Ok(())
}

fn execute(plan: &ExtractPlan, job: &mut Job) -> Result<(), Stop> {
    job.progress.total_items = (plan.files.len() + plan.dirs.len()) as u64;
    job.progress.total_bytes = plan.total_bytes;
    job.progress.counted = true;
    job.tick(true);
    for dir in &plan.dirs {
        fs::create_dir_all(dir).map_err(io_at(dir))?;
        job.progress.done_items += 1;
    }
    match plan.kind {
        Kind::Zip => extract_zip(plan, job),
        Kind::Rar => extract_rar(plan, job),
    }
}

pub fn run_extract(plan: ExtractPlan, job: &mut Job) -> Outcome {
    let result = execute(&plan, job);
    job.progress.current = None;
    job.tick(true);
    let mut outcome = Outcome {
        job_id: job.progress.job_id,
        mode: TransferMode::Extract,
        destination: plan.destination.to_string_lossy().into_owned(),
        created: plan.created.iter().map(|p| p.to_string_lossy().into_owned()).collect(),
        skipped: plan.skipped,
        cancelled: false,
        error: None,
    };
    match result {
        Ok(()) => {}
        Err(Stop::Cancelled) => outcome.cancelled = true,
        Err(Stop::Failed(e)) => outcome.error = Some(e),
    }
    outcome
}

// --- comprimir ------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressRequest {
    pub sources: Vec<String>,
    /// Carpeta donde se crea el comprimido.
    pub destination: String,
    /// Nombre sin extensión; si ya existe se añade «(2)», «(3)»…
    pub name: String,
    /// "zip", "rar" o "7z".
    pub format: String,
}

pub struct CompressPlan {
    sources: Vec<PathBuf>,
    output: PathBuf,
    format: String,
    /// Programa externo para RAR y 7z; ZIP se escribe aquí mismo.
    external: Option<PathBuf>,
    destination: PathBuf,
}

pub fn plan_compress(request: &CompressRequest) -> Result<CompressPlan, AppError> {
    let destination = PathBuf::from(&request.destination);
    let meta = fs::metadata(&destination).map_err(|e| AppError::from_io(e, &destination))?;
    if !meta.is_dir() {
        return Err(AppError::NotADirectory(request.destination.clone()));
    }
    let (ext, external) = match request.format.as_str() {
        "zip" => ("zip", None),
        "rar" | "7z" => {
            let program = crate::system::external_compressor(&request.format).ok_or_else(|| {
                AppError::Io(format!("Para crear archivos {} hace falta instalar su programa.", request.format.to_uppercase()))
            })?;
            (if request.format == "rar" { "rar" } else { "7z" }, Some(program))
        }
        other => return Err(AppError::Io(format!("Formato de compresión desconocido: {other}."))),
    };
    let name = request.name.trim();
    validate_name(&format!("{name}.{ext}"))?;
    let mut sources = Vec::new();
    for raw in &request.sources {
        let path = PathBuf::from(raw);
        if raw.starts_with(PREFIX) || !path.is_absolute() {
            return Err(AppError::InvalidPath(raw.clone()));
        }
        fs::symlink_metadata(&path).map_err(|e| AppError::from_io(e, &path))?;
        sources.push(path);
    }
    if sources.is_empty() {
        return Err(AppError::Io("No hay nada que comprimir.".into()));
    }
    let output = unique_child(&destination, name, Some(ext));
    Ok(CompressPlan { sources, output, format: request.format.clone(), external, destination })
}

/// Milisegundos Unix a fecha civil (UTC), inverso de `civil_to_millis`.
fn civil_from_secs(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day, rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn zip_time(meta: &fs::Metadata) -> Option<zip::DateTime> {
    let secs = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    let (y, mo, d, h, mi, s) = civil_from_secs(secs);
    zip::DateTime::from_date_and_time(y as u16, mo as u8, d as u8, h as u8, mi as u8, s as u8).ok()
}

fn zip_options(meta: &fs::Metadata) -> zip::write::SimpleFileOptions {
    let mut options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .large_file(meta.len() >= u32::MAX as u64);
    if let Some(time) = zip_time(meta) {
        options = options.last_modified_time(time);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        options = options.unix_permissions(meta.permissions().mode());
    }
    options
}

type ZipOut = zip::ZipWriter<io::BufWriter<File>>;

fn zip_add(zip: &mut ZipOut, path: &Path, name: &str, job: &mut Job, buffer: &mut [u8]) -> Result<(), Stop> {
    if job.cancelled() {
        return Err(Stop::Cancelled);
    }
    let failed = |e: zip::result::ZipError| Stop::Failed(AppError::Io(format!("No se pudo escribir el ZIP: {e}")));
    let meta = fs::symlink_metadata(path).map_err(io_at(path))?;
    job.progress.current = Some(name_of(path));
    if meta.is_dir() {
        zip.add_directory(format!("{name}/"), zip_options(&meta)).map_err(failed)?;
        let mut children: Vec<_> = fs::read_dir(path).map_err(io_at(path))?.flatten().collect();
        children.sort_by_key(|c| c.file_name());
        for child in children {
            let child_name = format!("{name}/{}", child.file_name().to_string_lossy());
            zip_add(zip, &child.path(), &child_name, job, buffer)?;
        }
    } else if meta.is_file() {
        zip.start_file(name, zip_options(&meta)).map_err(failed)?;
        let mut reader = File::open(path).map_err(io_at(path))?;
        loop {
            if job.cancelled() {
                return Err(Stop::Cancelled);
            }
            let read = reader.read(buffer).map_err(io_at(path))?;
            if read == 0 {
                break;
            }
            zip.write_all(&buffer[..read]).map_err(|e| Stop::Failed(AppError::Io(format!("No se pudo escribir el ZIP: {e}"))))?;
            job.progress.done_bytes += read as u64;
            job.tick(false);
        }
    }
    // Los enlaces simbólicos no se guardan: al extraer en otro equipo no apuntarían a nada.
    job.progress.done_items += 1;
    job.tick(false);
    Ok(())
}

fn compress_zip(plan: &CompressPlan, job: &mut Job) -> Result<(), Stop> {
    for source in &plan.sources {
        transfer::count(source, job)?;
    }
    job.progress.counted = true;
    job.tick(true);
    let file = OpenOptions::new().write(true).create_new(true).open(&plan.output).map_err(io_at(&plan.output))?;
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
    let mut buffer = vec![0u8; CHUNK];
    for source in &plan.sources {
        zip_add(&mut zip, source, &name_of(source), job, &mut buffer)?;
    }
    zip.finish().map_err(|e| Stop::Failed(AppError::Io(format!("No se pudo terminar el ZIP: {e}"))))?;
    Ok(())
}

fn compress_external(plan: &CompressPlan, program: &Path, job: &mut Job) -> Result<(), Stop> {
    job.progress.total_items = plan.sources.len() as u64;
    job.progress.counted = true;
    job.progress.current = plan.sources.first().map(|s| name_of(s));
    job.tick(true);
    let mut command = std::process::Command::new(program);
    if plan.format == "rar" {
        // -ep1: guarda cada elemento con su nombre, sin la ruta completa.
        command.args(["a", "-r", "-ep1", "-idq", "-y"]);
    } else {
        command.args(["a", "-y"]);
    }
    let mut child = command
        .arg(&plan.output)
        .args(&plan.sources)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| Stop::Failed(AppError::Io(format!("No se pudo iniciar «{}»: {e}", program.display()))))?;
    loop {
        if job.cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Stop::Cancelled);
        }
        match child.try_wait().map_err(io_at(program))? {
            Some(status) if status.success() => break,
            Some(status) => {
                return Err(Stop::Failed(AppError::Io(format!(
                    "«{}» terminó con un error ({status}).",
                    name_of(program)
                ))));
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    job.progress.done_items = job.progress.total_items;
    Ok(())
}

pub fn run_compress(plan: CompressPlan, job: &mut Job) -> Outcome {
    let result = match &plan.external {
        Some(program) => compress_external(&plan, program, job),
        None => compress_zip(&plan, job),
    };
    job.progress.current = None;
    job.tick(true);
    let mut outcome = Outcome {
        job_id: job.progress.job_id,
        mode: TransferMode::Compress,
        destination: plan.destination.to_string_lossy().into_owned(),
        created: vec![plan.output.to_string_lossy().into_owned()],
        skipped: 0,
        cancelled: false,
        error: None,
    };
    match result {
        Ok(()) => {}
        Err(stop) => {
            // Un comprimido a medias no sirve: se borra.
            let _ = fs::remove_file(&plan.output);
            outcome.created.clear();
            match stop {
                Stop::Cancelled => outcome.cancelled = true,
                Stop::Failed(e) => outcome.error = Some(e),
            }
        }
    }
    outcome
}

/// Extrae un archivo suelto a una carpeta temporal para abrirlo con su aplicación.
pub fn extract_for_opening(loc: &str, cache: &ArchiveCache, open_dir: &Path) -> Result<PathBuf, AppError> {
    let (archive, inner) = parse_location(loc)?;
    let all = cache.entries(&archive)?;
    let entry = all
        .iter()
        .find(|e| e.path == inner && !e.is_dir)
        .ok_or_else(|| AppError::NotFound(format!("{}/{inner}", archive.display())))?;
    if entry.encrypted {
        return Err(protected(&archive));
    }
    let stamp = fs::metadata(&archive).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    let folder = open_dir.join(format!("{:x}", md5::compute(format!("{}\n{stamp:?}", archive.display()))));
    let target = folder.join(&inner);
    if fs::metadata(&target).is_ok_and(|m| m.len() == entry.size) {
        return Ok(target);
    }
    let plan = ExtractPlan {
        archive: archive.clone(),
        kind: kind_of(&archive).ok_or_else(|| AppError::InvalidPath(loc.to_string()))?,
        files: HashMap::from([(inner.clone(), (target.clone(), true))]),
        dirs: Vec::new(),
        total_bytes: entry.size,
        created: vec![target.clone()],
        skipped: 0,
        destination: folder,
    };
    let never = AtomicBool::new(false);
    let mut quiet = |_: &Progress| {};
    let mut job = Job::new(0, &never, &mut quiet);
    match execute(&plan, &mut job) {
        Ok(()) => Ok(target),
        Err(Stop::Cancelled) => Err(AppError::Io("Se canceló la apertura.".into())),
        Err(Stop::Failed(e)) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;
    use zip::write::SimpleFileOptions;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
    }

    fn make_zip(path: &Path) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        let options = SimpleFileOptions::default();
        for (name, body) in [("docs/a.txt", "uno"), ("docs/sub/b.txt", "dos"), ("raiz.txt", "tres"), ("../fuera.txt", "malicioso")] {
            zip.start_file(name, options).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn names(listing: &DirListing) -> Vec<(String, bool)> {
        listing.entries.iter().map(|e| (e.name.clone(), e.is_dir)).collect()
    }

    fn quiet_job<'a>(flag: &'a AtomicBool, report: &'a mut dyn FnMut(&Progress)) -> Job<'a> {
        Job::new(7, flag, report)
    }

    #[test]
    fn locations_round_trip_and_reject_escapes() {
        // Rutas absolutas en el formato de cada sistema (/tmp/… o C:\…\Temp\…).
        let photos = std::env::temp_dir().join("fotos.zip");
        let rar = std::env::temp_dir().join("x.rar").display().to_string();
        let loc = location(&photos, "a/b");
        assert_eq!(parse_location(&loc).unwrap(), (photos, "a/b".to_string()));
        assert_eq!(parse_location(&format!("archive:{rar}::")).unwrap().1, "");
        assert!(parse_location(&format!("archive:{rar}::../../etc")).is_err());
        assert!(parse_location(&rar).is_err());
        assert!(parse_location("archive:x.rar::a").is_err(), "la ruta del comprimido debe ser absoluta");
        assert_eq!(normalize("a\\b/./c"), Some("a/b/c".into()));
        assert_eq!(normalize("../x"), None);
    }

    #[test]
    fn civil_dates_round_trip() {
        let ms = civil_to_millis(2026, 12, 4, 10, 20, 30).unwrap();
        assert_eq!(civil_from_secs(ms / 1000), (2026, 12, 4, 10, 20, 30));
    }

    #[test]
    fn compresses_to_zip_and_reads_it_back() {
        let tmp = TempDir::new("comprimir");
        fs::create_dir_all(tmp.0.join("proyecto/src")).unwrap();
        fs::write(tmp.0.join("proyecto/src/main.rs"), b"fn main() {}").unwrap();
        fs::write(tmp.0.join("notas.txt"), b"hola").unwrap();
        let request = CompressRequest {
            sources: vec![tmp.0.join("proyecto").to_string_lossy().into(), tmp.0.join("notas.txt").to_string_lossy().into()],
            destination: tmp.0.to_string_lossy().into(),
            name: "entrega".into(),
            format: "zip".into(),
        };
        let flag = AtomicBool::new(false);
        let mut report = |_: &Progress| {};
        let outcome = run_compress(plan_compress(&request).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert!(outcome.created[0].ends_with("entrega.zip"));

        let cache = ArchiveCache::default();
        let archive = tmp.0.join("entrega.zip");
        let root = list(&location(&archive, ""), &cache).unwrap();
        assert_eq!(names(&root), [("notas.txt".to_string(), false), ("proyecto".to_string(), true)]);
        let src = list(&location(&archive, "proyecto/src"), &cache).unwrap();
        assert_eq!(src.entries[0].size, Some(12));
        // La fecha se conserva (no queda en 1980).
        assert!(src.entries[0].modified.unwrap() > civil_to_millis(2020, 1, 1, 0, 0, 0).unwrap());

        // Un segundo comprimido con el mismo nombre no pisa el primero.
        let mut report = |_: &Progress| {};
        let again = run_compress(plan_compress(&request).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(again.created[0].ends_with("entrega (2).zip"));
    }

    #[test]
    fn cancelled_compression_leaves_nothing() {
        let tmp = TempDir::new("comprimir-cancelar");
        fs::write(tmp.0.join("a.txt"), b"x").unwrap();
        let request = CompressRequest {
            sources: vec![tmp.0.join("a.txt").to_string_lossy().into()],
            destination: tmp.0.to_string_lossy().into(),
            name: "a".into(),
            format: "zip".into(),
        };
        let flag = AtomicBool::new(true);
        let mut report = |_: &Progress| {};
        let outcome = run_compress(plan_compress(&request).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(outcome.cancelled);
        assert!(!tmp.0.join("a.zip").exists());
    }

    #[test]
    fn dos_dates_decode() {
        // 2006-07-23 10:20:30 en formato MS-DOS.
        let value = ((2006 - 1980) << 25) | (7 << 21) | (23 << 16) | (10 << 11) | (20 << 5) | 15;
        assert_eq!(dos_time(value), Some(1_153_650_030_000));
    }

    #[test]
    fn browses_a_zip_like_a_folder() {
        let tmp = TempDir::new("zip-navegar");
        let archive = tmp.0.join("paquete.zip");
        make_zip(&archive);
        let cache = ArchiveCache::default();

        let root = list(&location(&archive, ""), &cache).unwrap();
        assert_eq!(names(&root), [("docs".to_string(), true), ("raiz.txt".to_string(), false)]);
        assert_eq!(root.parent.as_deref(), Some(tmp.0.to_str().unwrap()));
        assert_eq!(root.segments.last().unwrap().path, location(&archive, ""));

        let docs = list(&location(&archive, "docs"), &cache).unwrap();
        assert_eq!(names(&docs), [("a.txt".to_string(), false), ("sub".to_string(), true)]);
        assert_eq!(docs.entries[0].size, Some(3));
        assert!(docs.entries[0].readonly);
        assert!(list(&location(&archive, "no-existe"), &cache).is_err());
    }

    #[test]
    fn extracts_everything_into_a_new_folder_and_blocks_zip_slip() {
        let tmp = TempDir::new("zip-extraer");
        let archive = tmp.0.join("paquete.zip");
        make_zip(&archive);
        let cache = ArchiveCache::default();
        let request = ExtractRequest { archive: archive.to_string_lossy().into(), items: None, destination: None, conflict: ConflictPolicy::KeepBoth };

        let flag = AtomicBool::new(false);
        let mut last = Progress::default();
        let mut report = |p: &Progress| last = p.clone();
        let outcome = run_extract(plan_extract(&request, &cache).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert_eq!(fs::read_to_string(tmp.0.join("paquete/docs/sub/b.txt")).unwrap(), "dos");
        assert!(!tmp.0.join("fuera.txt").exists(), "una ruta con .. nunca sale del destino");
        assert_eq!(last.done_bytes, 10);
        assert_eq!(outcome.destination, tmp.0.to_string_lossy());

        // Una segunda extracción no pisa la primera.
        let mut report = |_: &Progress| {};
        let again = run_extract(plan_extract(&request, &cache).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(again.created[0].ends_with("paquete (2)"));
    }

    #[test]
    fn extract_all_into_a_chosen_folder_creates_a_subfolder() {
        let tmp = TempDir::new("zip-elegida");
        let archive = tmp.0.join("paquete.zip");
        make_zip(&archive);
        let chosen = tmp.0.join("elegida");
        fs::create_dir(&chosen).unwrap();
        let request = ExtractRequest {
            archive: archive.to_string_lossy().into(),
            items: None,
            destination: Some(chosen.to_string_lossy().into()),
            conflict: ConflictPolicy::KeepBoth,
        };
        let flag = AtomicBool::new(false);
        let mut report = |_: &Progress| {};
        let outcome = run_extract(plan_extract(&request, &ArchiveCache::default()).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        assert!(chosen.join("paquete/raiz.txt").exists());
        assert_eq!(outcome.destination, chosen.to_string_lossy());
    }

    #[test]
    fn extracts_selected_items_with_conflict_policy() {
        let tmp = TempDir::new("zip-elegidos");
        let archive = tmp.0.join("paquete.zip");
        make_zip(&archive);
        let dest = tmp.0.join("destino");
        fs::create_dir(&dest).unwrap();
        let cache = ArchiveCache::default();
        let request = |conflict| ExtractRequest {
            archive: archive.to_string_lossy().into(),
            items: Some(vec![location(&archive, "docs/sub"), location(&archive, "raiz.txt")]),
            destination: Some(dest.to_string_lossy().into()),
            conflict,
        };
        let flag = AtomicBool::new(false);
        let mut report = |_: &Progress| {};
        let first = run_extract(plan_extract(&request(ConflictPolicy::KeepBoth), &cache).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(first.error.is_none());
        assert_eq!(fs::read_to_string(dest.join("sub/b.txt")).unwrap(), "dos");
        assert_eq!(fs::read_to_string(dest.join("raiz.txt")).unwrap(), "tres");

        let mut report = |_: &Progress| {};
        let kept = run_extract(plan_extract(&request(ConflictPolicy::KeepBoth), &cache).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(kept.created.iter().any(|p| p.ends_with("raiz (2).txt")));

        let skipped = plan_extract(&request(ConflictPolicy::Skip), &cache).unwrap();
        assert_eq!(skipped.skipped, 2);
    }

    #[test]
    fn opens_a_single_file_from_a_zip() {
        let tmp = TempDir::new("zip-abrir");
        let archive = tmp.0.join("paquete.zip");
        make_zip(&archive);
        let cache = ArchiveCache::default();
        let opened = extract_for_opening(&location(&archive, "docs/a.txt"), &cache, &tmp.0.join("abiertos")).unwrap();
        assert_eq!(fs::read_to_string(&opened).unwrap(), "uno");
    }

    #[test]
    fn reads_and_extracts_rar() {
        let tmp = TempDir::new("rar");
        let archive = tmp.0.join("version.rar");
        fs::copy(fixture("version.rar"), &archive).unwrap();
        let cache = ArchiveCache::default();
        let root = list(&location(&archive, ""), &cache).unwrap();
        assert_eq!(names(&root), [("VERSION".to_string(), false)]);

        let request = ExtractRequest { archive: archive.to_string_lossy().into(), items: None, destination: None, conflict: ConflictPolicy::KeepBoth };
        let flag = AtomicBool::new(false);
        let mut report = |_: &Progress| {};
        let outcome = run_extract(plan_extract(&request, &cache).unwrap(), &mut quiet_job(&flag, &mut report));
        assert!(outcome.error.is_none(), "{:?}", outcome.error);
        let extracted = fs::read_to_string(tmp.0.join("version/VERSION")).unwrap();
        assert!(!extracted.trim().is_empty());

        let solid = tmp.0.join("solid.rar");
        fs::copy(fixture("solid.rar"), &solid).unwrap();
        assert!(!list(&location(&solid, ""), &cache).unwrap().entries.is_empty());
    }

    #[test]
    fn password_protected_rar_reports_a_clear_error() {
        let tmp = TempDir::new("rar-clave");
        let cache = ArchiveCache::default();
        let archive = tmp.0.join("crypted.rar");
        fs::copy(fixture("crypted.rar"), &archive).unwrap();
        let request = ExtractRequest { archive: archive.to_string_lossy().into(), items: None, destination: None, conflict: ConflictPolicy::KeepBoth };
        let result = list(&location(&archive, ""), &cache).and_then(|_| plan_extract(&request, &cache).map(|_| ()));
        let message = result.expect_err("un comprimido con contraseña no se extrae").to_string();
        assert!(message.contains("contraseña"), "{message}");
    }

    #[test]
    fn locked_rar_is_readable() {
        // «Bloqueado» en RAR significa que no se puede modificar, no que tenga clave.
        let tmp = TempDir::new("rar-bloqueado");
        let archive = tmp.0.join("locked.rar");
        fs::copy(fixture("locked.rar"), &archive).unwrap();
        let listing = list(&location(&archive, ""), &ArchiveCache::default()).unwrap();
        assert_eq!(listing.entries.len(), 1);
    }
}
