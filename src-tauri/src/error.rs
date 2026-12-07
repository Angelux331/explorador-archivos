use std::{io, path::Path};

use serde::{Serialize, Serializer, ser::SerializeStruct};

/// Error que reciben los comandos del frontend como `{ kind, message }`.
/// Los mensajes ya están redactados para mostrarse al usuario.
#[derive(Debug, Clone, thiserror::Error)]
pub enum AppError {
    #[error("No se encuentra «{0}». Comprueba la ruta e inténtalo de nuevo.")]
    NotFound(String),
    #[error("No tienes permiso para acceder a «{0}».")]
    PermissionDenied(String),
    #[error("«{0}» no es una carpeta.")]
    NotADirectory(String),
    #[error("La ruta «{0}» no es válida.")]
    InvalidPath(String),
    /// El texto ya explica qué falla en el nombre.
    #[error("{0}")]
    InvalidName(String),
    #[error("Ya existe un elemento llamado «{0}» en esta ubicación.")]
    AlreadyExists(String),
    #[error("{0}")]
    Io(String),
}

impl AppError {
    pub fn from_io(err: io::Error, path: &Path) -> Self {
        let shown = path.display().to_string();
        match err.kind() {
            io::ErrorKind::NotFound => Self::NotFound(shown),
            io::ErrorKind::PermissionDenied => Self::PermissionDenied(shown),
            io::ErrorKind::NotADirectory => Self::NotADirectory(shown),
            io::ErrorKind::AlreadyExists => Self::AlreadyExists(
                path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(shown),
            ),
            io::ErrorKind::StorageFull => Self::Io(format!("No queda espacio en el disco para «{shown}».")),
            io::ErrorKind::ReadOnlyFilesystem => {
                Self::Io(format!("«{shown}» está en una unidad de solo lectura."))
            }
            _ => Self::Io(format!("Error al acceder a «{shown}»: {err}")),
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Self::NotFound(_) => "notFound",
            Self::PermissionDenied(_) => "permissionDenied",
            Self::NotADirectory(_) => "notADirectory",
            Self::InvalidPath(_) => "invalidPath",
            Self::InvalidName(_) => "invalidName",
            Self::AlreadyExists(_) => "alreadyExists",
            Self::Io(_) => "io",
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}
