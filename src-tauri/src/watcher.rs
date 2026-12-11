//! Vigila la carpeta abierta para que la lista se actualice sola cuando otra
//! aplicación (el visor de fotos, el Explorador de Windows, una descarga…)
//! crea, borra o renombra algo en ella.
//!
//! Usa la vigilancia del sistema a través del crate `notify`:
//! `ReadDirectoryChangesW` en Windows e `inotify` en Linux. Solo la carpeta
//! abierta, sin subcarpetas. Los cambios se agrupan: un borrado de quinientos
//! archivos da un único aviso cuando la carpeta se queda tranquila.

use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        mpsc::{self, RecvTimeoutError},
    },
    time::{Duration, Instant},
};

use notify::{
    Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{MetadataKind, ModifyKind},
};

use crate::error::AppError;

/// Tras el último cambio, cuánto se espera a que la carpeta se quede quieta.
const QUIET: Duration = Duration::from_millis(250);
/// Aunque no pare (una descarga que crece), se avisa al menos con este ritmo.
const MAX_WAIT: Duration = Duration::from_millis(1000);

/// Lo que se avisa a la interfaz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Algo cambió dentro: hay que volver a leer la carpeta.
    Changed,
    /// La propia carpeta ya no existe (se borró, se movió o se desmontó la unidad).
    Gone,
}

/// La carpeta vigilada ahora. Al cambiar de carpeta se suelta la anterior:
/// soltar el vigilante cierra su canal y su hilo termina solo.
#[derive(Default)]
pub struct FolderWatcher {
    active: Mutex<Option<RecommendedWatcher>>,
}

impl FolderWatcher {
    /// Empieza a vigilar `path` (y deja la anterior). `None` deja de vigilar.
    pub fn watch(&self, path: Option<&Path>, mut on_change: impl FnMut(Change) + Send + 'static) -> Result<(), AppError> {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        *active = None;
        let Some(path) = path else { return Ok(()) };
        if !path.is_dir() {
            return Ok(());
        }

        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })
        .map_err(|e| AppError::Io(format!("No se pudo vigilar la carpeta: {e}")))?;
        watcher
            .watch(path, RecursiveMode::NonRecursive)
            .map_err(|e| AppError::Io(format!("No se pudo vigilar «{}»: {e}", path.display())))?;

        let folder = path.to_path_buf();
        std::thread::Builder::new()
            .name("vigilar-carpeta".into())
            .spawn(move || run(&folder, &rx, &mut on_change))
            .map_err(|e| AppError::Io(format!("No se pudo vigilar la carpeta: {e}")))?;
        *active = Some(watcher);
        Ok(())
    }
}

/// Espera cambios, los agrupa y avisa. Termina cuando se suelta el vigilante.
fn run(folder: &PathBuf, rx: &mpsc::Receiver<notify::Result<Event>>, on_change: &mut dyn FnMut(Change)) {
    loop {
        // Espera al primer cambio que importe.
        match rx.recv() {
            Ok(Ok(event)) if relevant(&event) => {}
            Ok(_) => continue,
            Err(_) => return,
        }
        // Agrupa los que siguen hasta que la carpeta se quede quieta.
        let first = Instant::now();
        loop {
            let left = MAX_WAIT.saturating_sub(first.elapsed());
            if left.is_zero() {
                break;
            }
            match rx.recv_timeout(QUIET.min(left)) {
                Ok(_) => continue,
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        on_change(if folder.is_dir() { Change::Changed } else { Change::Gone });
    }
}

/// Crear, borrar, renombrar o escribir importan; abrir o leer un archivo no
/// (si contaran, leer las miniaturas volvería a disparar la recarga sin fin).
pub fn relevant(event: &Event) -> bool {
    match &event.kind {
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Any => true,
        EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime)) => false,
        EventKind::Modify(_) => true,
        EventKind::Access(_) | EventKind::Other => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;
    use notify::event::{AccessKind, CreateKind, RemoveKind};
    use std::fs;

    #[test]
    fn reading_files_does_not_count() {
        assert!(relevant(&Event::new(EventKind::Create(CreateKind::File))));
        assert!(relevant(&Event::new(EventKind::Remove(RemoveKind::File))));
        assert!(!relevant(&Event::new(EventKind::Access(AccessKind::Read))));
        assert!(!relevant(&Event::new(EventKind::Modify(ModifyKind::Metadata(MetadataKind::AccessTime)))));
    }

    /// Espera el siguiente aviso, o None si no llega a tiempo.
    fn next(rx: &mpsc::Receiver<Change>) -> Option<Change> {
        rx.recv_timeout(Duration::from_secs(5)).ok()
    }

    #[test]
    fn deleting_a_file_from_outside_is_noticed_once() {
        let tmp = TempDir::new("vigilar");
        let dir = tmp.0.join("carpeta");
        fs::create_dir(&dir).unwrap();
        for i in 0..20 {
            fs::write(dir.join(format!("f{i}.txt")), b"x").unwrap();
        }
        let watcher = FolderWatcher::default();
        let (tx, rx) = mpsc::channel();
        watcher.watch(Some(&dir), move |c| {
            let _ = tx.send(c);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(200));

        // Veinte borrados seguidos: un solo aviso.
        for i in 0..20 {
            fs::remove_file(dir.join(format!("f{i}.txt"))).unwrap();
        }
        assert_eq!(next(&rx), Some(Change::Changed));
        assert!(rx.recv_timeout(Duration::from_millis(800)).is_err(), "más de un aviso por un solo grupo de cambios");

        // Leer un archivo no avisa.
        fs::write(dir.join("leer.txt"), b"hola").unwrap();
        assert_eq!(next(&rx), Some(Change::Changed));
        let _ = fs::read(dir.join("leer.txt")).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(800)).is_err(), "leer un archivo no debería avisar");
    }

    #[test]
    fn stops_when_told_to() {
        let tmp = TempDir::new("vigilar-parar");
        let watcher = FolderWatcher::default();
        let (tx, rx) = mpsc::channel();
        watcher.watch(Some(&tmp.0), move |c| {
            let _ = tx.send(c);
        })
        .unwrap();
        watcher.watch(None, |_| {}).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        fs::write(tmp.0.join("nuevo.txt"), b"x").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(800)).is_err());
    }

    #[test]
    fn a_deleted_folder_is_reported_as_gone() {
        let tmp = TempDir::new("vigilar-borrada");
        let dir = tmp.0.join("se-va");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("a.txt"), b"x").unwrap();
        let watcher = FolderWatcher::default();
        let (tx, rx) = mpsc::channel();
        watcher.watch(Some(&dir), move |c| {
            let _ = tx.send(c);
        })
        .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        fs::remove_dir_all(&dir).unwrap();
        // El borrado del contenido puede llegar antes; lo que importa es que acabe en «Gone».
        let mut got = Vec::new();
        while let Some(c) = next(&rx) {
            got.push(c.clone());
            if c == Change::Gone {
                break;
            }
        }
        assert_eq!(got.last(), Some(&Change::Gone), "{got:?}");
    }
}
