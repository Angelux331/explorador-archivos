//! Miniaturas de archivos e iconos propios de los programas.
//!
//! Windows: el Shell (IShellItemImageFactory), que da lo mismo que el
//! Explorador: fotos, vídeo, PDF, Office y lo que añadan los programas
//! instalados.
//!
//! Linux: primero la caché compartida del escritorio (~/.cache/thumbnails,
//! especificación de freedesktop.org); si no hay una vigente, los generadores
//! instalados en el sistema (/usr/share/thumbnailers: imágenes, PDF, vídeo,
//! fuentes…) ejecutados dentro de un entorno aislado con bubblewrap, como hace
//! Nautilus. Sin bubblewrap no se ejecuta ningún generador externo.
//!
//! En cualquier sistema, como último recurso: decodificación propia de las
//! imágenes más comunes.
//!
//! Programas: el icono que llevan dentro (.exe, .scr…; en Windows también
//! accesos directos .lnk/.url e instaladores .msi) y, en Linux, el icono que
//! declaran los lanzadores .desktop.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
    time::UNIX_EPOCH,
};

use crate::error::AppError;

/// Lado mayor de las miniaturas, en píxeles («large» en freedesktop).
pub const SIZE: u32 = 256;
/// Sube este número cuando cambie la forma de generar miniaturas: los archivos
/// que fallaron con la lógica anterior se vuelven a intentar.
const FAIL_VERSION: &str = "v4";

/// Archivos cuyo «icono» es el suyo propio, no el de su tipo.
fn is_program(path: &Path) -> bool {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "exe" | "scr" | "cpl" => true,
        "lnk" | "url" | "msi" | "appref-ms" => cfg!(windows),
        _ => false,
    }
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Carpeta de caché de miniaturas (también guarda los iconos de aplicaciones).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn cache_root() -> Option<&'static Path> {
    ROOT.get().map(PathBuf::as_path)
}
/** Un fallo recordado se vuelve a intentar pasado este tiempo. */
const FAIL_EXPIRY: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// Resultado de un intento de generar una miniatura.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attempt {
    Made,
    /// El generador terminó sin miniatura válida: se recuerda (y caduca).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Failed,
    /// No se pudo ni intentar (el sistema estaba ocupado, no arrancó el proceso…):
    /// no se recuerda, se reintentará la próxima vez.
    Transient,
    /// Nadie sabe generar este tipo: se recuerda.
    Unsupported,
}
/// No se decodifican en el proceso imágenes más pesadas que esto.
const MAX_DECODE_BYTES: u64 = 64 * 1024 * 1024;

fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Devuelve la ruta de una miniatura PNG, o `None` si el tipo no la admite
/// o el generador falló (el fallo se recuerda para no reintentar sin parar).
pub fn thumbnail(path: &Path, cache_dir: &Path) -> Result<Option<String>, AppError> {
    if !path.is_absolute() {
        return Err(AppError::InvalidPath(path.display().to_string()));
    }
    let meta = fs::metadata(path).map_err(|e| AppError::from_io(e, path))?;
    if meta.is_dir() || meta.len() == 0 {
        return Ok(None);
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let uri = url::Url::from_file_path(path)
        .map_err(|_| AppError::InvalidPath(path.display().to_string()))?
        .to_string();

    // Lanzadores de Linux: su icono está en el tema de iconos del sistema (PNG o SVG).
    #[cfg(target_os = "linux")]
    if path.extension().is_some_and(|e| e == "desktop") {
        return Ok(crate::apps::desktop_file_icon(path));
    }

    #[cfg(target_os = "linux")]
    if !is_program(path) {
        if let Some(found) = linux::system_cached(&uri, mtime) {
            return Ok(Some(lossy(&found)));
        }
    }

    let key = format!("{:x}", md5::compute(format!("{uri}\n{mtime}\n{SIZE}")));
    let target = cache_dir.join(SIZE.to_string()).join(format!("{key}.png"));
    // Los fallos se recuerdan por versión del generador: si la lógica mejora,
    // se reintentan los archivos que antes fallaron.
    let failed = cache_dir.join("fail").join(FAIL_VERSION).join(&key);
    if target.is_file() {
        return Ok(Some(lossy(&target)));
    }
    if let Ok(meta) = fs::metadata(&failed) {
        let fresh = meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age < FAIL_EXPIRY);
        if fresh {
            return Ok(None);
        }
        let _ = fs::remove_file(&failed);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| AppError::from_io(e, parent))?;
    }

    match generate(path, &target, cache_dir) {
        Attempt::Made => Ok(Some(lossy(&target))),
        Attempt::Transient => Ok(None),
        Attempt::Failed | Attempt::Unsupported => {
            if let Some(parent) = failed.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&failed, b"");
            Ok(None)
        }
    }
}

// --- vista previa de carpetas ---------------------------------------------------

/// Lo que se asoma por una carpeta en las vistas de iconos, como en Windows 11:
/// miniaturas de lo que contiene o, si solo hay otros archivos, hojas en blanco.
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderPreview {
    /// Hasta dos miniaturas (la primera va delante).
    pub thumbnails: Vec<String>,
    /// Tiene algún archivo visible: aunque no haya miniaturas se dibuja una hoja.
    pub has_files: bool,
}

/// Tipos cuyo contenido se ve en la vista previa (no los iconos de programas).
const PREVIEW_EXTENSIONS: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "gif", "webp", "bmp", "heic", "heif", "avif", "tif", "tiff", "jxl", "svg",
    "mp4", "mkv", "webm", "avi", "mov", "m4v", "wmv", "mpg", "mpeg", "3gp", "ogv", "pdf", "docx", "pptx", "xlsx", "psd",
];
const PREVIEW_COUNT: usize = 2;
/// Como mucho se intenta generar esto por carpeta, para que una carpeta llena
/// de vídeos rotos no retenga la cola.
const PREVIEW_ATTEMPTS: usize = 4;
/// Solo se miran los primeros elementos: una carpeta con 100 000 archivos no
/// debe costar más que una normal.
const PREVIEW_SCAN: usize = 400;

pub fn folder_preview(dir: &Path, cache_dir: &Path) -> Result<FolderPreview, AppError> {
    if !dir.is_absolute() {
        return Err(AppError::InvalidPath(dir.display().to_string()));
    }
    let reader = fs::read_dir(dir).map_err(|e| AppError::from_io(e, dir))?;
    let mut has_files = false;
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for item in reader.flatten().take(PREVIEW_SCAN) {
        let Ok(meta) = item.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        if crate::listing::is_hidden(&name, Some(&meta)) {
            continue;
        }
        has_files = true;
        let ext = Path::new(&name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if meta.len() > 0 && PREVIEW_EXTENSIONS.contains(&ext.as_str()) {
            candidates.push((name.to_lowercase(), item.path()));
        }
    }
    // En orden de nombre, como se ven al entrar.
    candidates.sort();
    let mut thumbnails = Vec::new();
    for (_, path) in candidates.iter().take(PREVIEW_ATTEMPTS) {
        if let Ok(Some(found)) = thumbnail(path, cache_dir) {
            thumbnails.push(found);
            if thumbnails.len() == PREVIEW_COUNT {
                break;
            }
        }
    }
    Ok(FolderPreview { thumbnails, has_files })
}

/// ¿Es un PNG completo y no vacío? Lo que cuenta es el archivo, no el código de
/// salida del generador (algunos terminan con error tras escribir bien).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn valid_png(path: &Path) -> bool {
    let mut head = [0u8; 8];
    fs::File::open(path)
        .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
        .is_ok_and(|_| head == *b"\x89PNG\r\n\x1a\n")
}

fn generate(path: &Path, target: &Path, cache_dir: &Path) -> Attempt {
    if is_program(path) {
        return match program_icon(path) {
            Some(icon) if save_png(&icon, target) => Attempt::Made,
            Some(_) => Attempt::Transient,
            None => Attempt::Unsupported,
        };
    }
    #[cfg(windows)]
    if let Some(image) = crate::win::shell_image(path, SIZE, false) {
        if save_png(&image, target) {
            return Attempt::Made;
        }
    }
    #[cfg(target_os = "linux")]
    let external = linux::generate_external(path, target, cache_dir);
    #[cfg(not(target_os = "linux"))]
    let external = {
        let _ = cache_dir;
        Attempt::Unsupported
    };
    if external == Attempt::Made {
        return Attempt::Made;
    }
    if generate_in_process(path, target) {
        return Attempt::Made;
    }
    external
}

/// Icono propio de un programa o acceso directo, recortado a su contenido.
fn program_icon(path: &Path) -> Option<image::RgbaImage> {
    #[cfg(windows)]
    if let Some(icon) = crate::win::shell_image(path, SIZE, true).and_then(trim_icon) {
        return Some(icon);
    }
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if matches!(ext.as_str(), "exe" | "scr" | "cpl") {
        return crate::pe_icon::extract(path).and_then(trim_icon);
    }
    None
}

/// Quita el margen transparente (el Shell centra los iconos pequeños en un
/// lienzo grande) y lo deja cuadrado y como mucho de SIZE px, para que el
/// icono ocupe su hueco en cualquier vista.
fn trim_icon(icon: image::RgbaImage) -> Option<image::RgbaImage> {
    let (w, h) = icon.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y, p) in icon.enumerate_pixels() {
        if p.0[3] > 8 {
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
        }
    }
    if x0 > x1 {
        return None; // Totalmente transparente.
    }
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let side = cw.max(ch);
    let mut square = image::RgbaImage::new(side, side);
    image::imageops::overlay(&mut square, &image::imageops::crop_imm(&icon, x0, y0, cw, ch).to_image(), ((side - cw) / 2) as i64, ((side - ch) / 2) as i64);
    if side > SIZE {
        square = image::imageops::resize(&square, SIZE, SIZE, image::imageops::FilterType::Lanczos3);
    }
    Some(square)
}

fn save_png(image: &image::RgbaImage, target: &Path) -> bool {
    let partial = target.with_extension("part");
    let ok = image.save_with_format(&partial, image::ImageFormat::Png).is_ok() && fs::rename(&partial, target).is_ok();
    if !ok {
        let _ = fs::remove_file(&partial);
    }
    ok
}

fn generate_in_process(path: &Path, target: &Path) -> bool {
    use image::ImageDecoder;

    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico") {
        return false;
    }
    if fs::metadata(path).map(|m| m.len() > MAX_DECODE_BYTES).unwrap_or(true) {
        return false;
    }
    let partial = target.with_extension("part");
    let result = (|| -> image::ImageResult<()> {
        let mut decoder = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder()?;
        let orientation = decoder.orientation()?;
        let mut img = image::DynamicImage::from_decoder(decoder)?;
        img.apply_orientation(orientation);
        img.thumbnail(SIZE, SIZE).save_with_format(&partial, image::ImageFormat::Png)?;
        fs::rename(&partial, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result.is_ok()
}

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        env,
        fs::{self, File},
        io::BufReader,
        path::{Path, PathBuf},
        process::{Command, Stdio},
        sync::{
            OnceLock,
            atomic::{AtomicU64, Ordering},
        },
        thread,
        time::{Duration, Instant},
    };

    use super::{Attempt, SIZE};

    const TIMEOUT: Duration = Duration::from_secs(15);
    // Mismos nombres que usa GNOME dentro de su entorno aislado: los perfiles
    // de AppArmor de Ubuntu (p. ej. el de evince-thumbnailer) solo permiten
    // leer y escribir /tmp/gnome-desktop-*.
    const SANDBOX_INPUT: &str = "/tmp/gnome-desktop-file-to-thumbnail";
    const SANDBOX_OUTPUT: &str = "/tmp/gnome-desktop-thumbnailer.png";
    const OUTPUT_NAME: &str = "gnome-desktop-thumbnailer.png";

    /// Miniatura vigente en la caché compartida: su `Thumb::MTime` debe
    /// coincidir con la fecha de modificación actual del archivo.
    pub fn system_cached(uri: &str, mtime: u64) -> Option<PathBuf> {
        let base = dirs::cache_dir()?.join("thumbnails");
        let name = format!("{:x}.png", md5::compute(uri));
        ["large", "x-large", "xx-large"]
            .iter()
            .map(|size| base.join(size).join(&name))
            .find(|candidate| recorded_mtime(candidate) == Some(mtime))
    }

    fn recorded_mtime(path: &Path) -> Option<u64> {
        let file = File::open(path).ok()?;
        let reader = png::Decoder::new(BufReader::new(file)).read_info().ok()?;
        reader
            .info()
            .uncompressed_latin1_text
            .iter()
            .find(|chunk| chunk.keyword == "Thumb::MTime")
            .and_then(|chunk| chunk.text.trim().parse().ok())
    }

    #[derive(Debug)]
    pub struct Thumbnailer {
        pub exec: Vec<String>,
        pub mime_types: Vec<String>,
    }

    /// Lee los `.thumbnailer` de XDG_DATA_HOME y XDG_DATA_DIRS una sola vez.
    fn thumbnailers() -> &'static [Thumbnailer] {
        static LIST: OnceLock<Vec<Thumbnailer>> = OnceLock::new();
        LIST.get_or_init(|| {
            crate::xdg::data_dirs()
                .iter()
                .filter_map(|d| fs::read_dir(d.join("thumbnailers")).ok())
                .flatten()
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "thumbnailer"))
                .filter_map(|e| fs::read_to_string(e.path()).ok())
                .filter_map(|text| parse_thumbnailer(&text))
                .collect()
        })
    }

    pub fn parse_thumbnailer(text: &str) -> Option<Thumbnailer> {
        let mut in_entry = false;
        let (mut exec, mut try_exec, mut mime) = (None, None, None);
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                in_entry = line == "[Thumbnailer Entry]";
                continue;
            }
            if !in_entry {
                continue;
            }
            if let Some((key, value)) = line.split_once('=') {
                match key.trim() {
                    "Exec" => exec = Some(value.trim().to_string()),
                    "TryExec" => try_exec = Some(value.trim().to_string()),
                    "MimeType" => mime = Some(value.trim().to_string()),
                    _ => {}
                }
            }
        }
        if let Some(program) = try_exec {
            crate::xdg::find_program(&program)?;
        }
        let exec = crate::xdg::split_exec(&exec?);
        if exec.is_empty() {
            return None;
        }
        let mime_types = mime?.split(';').filter(|m| !m.is_empty()).map(str::to_string).collect();
        Some(Thumbnailer { exec, mime_types })
    }

    /// bubblewrap, si está instalado y además funciona. Instalado no basta: sin
    /// espacios de nombres sin privilegios (Debian con esa opción desactivada,
    /// contenedores, algunos sistemas endurecidos) no puede arrancar nada, y
    /// entonces todas las miniaturas fallarían. Se comprueba una vez.
    fn sandbox() -> Option<&'static Path> {
        static WORKS: OnceLock<Option<PathBuf>> = OnceLock::new();
        WORKS
            .get_or_init(|| {
                let bwrap = ["/usr/bin/bwrap", "/bin/bwrap"].iter().map(PathBuf::from).find(|p| p.is_file())?;
                let works = Command::new(&bwrap)
                    .args(["--ro-bind", "/", "/", "--unshare-all", "--die-with-parent", "--", "true"])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|status| status.success());
                if !works && env::var_os("EXPLORADOR_THUMB_DEBUG").is_some() {
                    eprintln!("[miniaturas] bubblewrap no puede crear su entorno aislado: los generadores se ejecutan sin él");
                }
                works.then_some(bwrap)
            })
            .as_deref()
    }

    pub fn generate_external(path: &Path, target: &Path, cache_dir: &Path) -> Attempt {
        let sandbox = sandbox();
        // El contenido manda sobre la extensión: un SVG llamado «.webp» va al generador de SVG.
        let sniffed = crate::sniff::sniff(path);
        let guesses: Vec<&str> = match sniffed {
            Some((mime, _)) => vec![mime],
            None => mime_guess::from_path(path).iter_raw().collect(),
        };
        // Puede haber varios generadores para un tipo (p. ej. gdk-pixbuf y uno
        // propio de WebP): si el primero falla con ese archivo se prueba el siguiente.
        let candidates: Vec<&Thumbnailer> = thumbnailers()
            .iter()
            .filter(|t| t.mime_types.iter().any(|m| guesses.contains(&m.as_str())))
            .collect();
        if candidates.is_empty() {
            return Attempt::Unsupported;
        }
        let ext = sniffed.map(|(_, ext)| ext.to_string()).unwrap_or_else(|| {
            path.extension()
                .map(|e| e.to_string_lossy().chars().filter(char::is_ascii_alphanumeric).take(10).collect())
                .unwrap_or_default()
        });

        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let mut result = Attempt::Failed;
        for thumbnailer in candidates {
            let work = cache_dir.join(format!(
                "tmp-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            if fs::create_dir_all(&work).is_err() {
                return Attempt::Transient;
            }
            let mut attempt = run(sandbox, thumbnailer, path, &ext, &work);
            if attempt == Attempt::Made && fs::rename(work.join(OUTPUT_NAME), target).is_err() {
                attempt = Attempt::Transient;
            }
            let _ = fs::remove_dir_all(&work);
            match attempt {
                Attempt::Made => return Attempt::Made,
                // Si alguno no llegó ni a intentarlo, no se da el archivo por imposible.
                Attempt::Transient => result = Attempt::Transient,
                _ => {}
            }
        }
        result
    }

    /// Con bubblewrap, el archivo entra en el entorno aislado con un nombre fijo
    /// y de solo lectura; el generador no ve nada más del directorio personal ni
    /// tiene red. El /tmp del entorno es una carpeta temporal propia (`work`),
    /// donde el generador deja la miniatura.
    ///
    /// Sin un bubblewrap que funcione, el generador se ejecuta directamente
    /// (como en KDE, o en GNOME antes de aislarlos), con el mismo límite de
    /// tiempo, sobre un enlace al archivo con la extensión correcta y con su
    /// propia carpeta temporal.
    fn run(sandbox: Option<&Path>, thumbnailer: &Thumbnailer, input: &Path, ext: &str, work: &Path) -> Attempt {
        let input_name = |base: &str| if ext.is_empty() { base.to_string() } else { format!("{base}.{ext}") };
        let (inner_input, inner_output, uri) = match sandbox {
            Some(_) => {
                let inside = input_name(SANDBOX_INPUT);
                let uri = format!("file://{inside}");
                (inside, SANDBOX_OUTPUT.to_string(), uri)
            }
            None => {
                let link = work.join(input_name("entrada"));
                if std::os::unix::fs::symlink(input, &link).is_err() {
                    return Attempt::Transient;
                }
                let Ok(uri) = url::Url::from_file_path(&link) else { return Attempt::Transient };
                let output = work.join(OUTPUT_NAME);
                (link.to_string_lossy().into_owned(), output.to_string_lossy().into_owned(), uri.to_string())
            }
        };
        let size = SIZE.to_string();

        let program: Vec<String> = thumbnailer
            .exec
            .iter()
            .map(|arg| {
                arg.replace("%%", "\u{0}")
                    .replace("%s", &size)
                    .replace("%u", &uri)
                    .replace("%i", &inner_input)
                    .replace("%o", &inner_output)
                    .replace('\u{0}', "%")
            })
            .collect();

        let mut cmd = match sandbox {
            Some(bwrap) => {
                let mut cmd = Command::new(bwrap);
                cmd.args(["--ro-bind", "/usr", "/usr"]);
                for dir in ["/lib", "/lib64", "/lib32", "/bin", "/sbin"] {
                    match fs::read_link(dir) {
                        Ok(link) => {
                            cmd.arg("--symlink").arg(link).arg(dir);
                        }
                        Err(_) if Path::new(dir).is_dir() => {
                            cmd.args(["--ro-bind", dir, dir]);
                        }
                        Err(_) => {}
                    }
                }
                for optional in ["/etc/ld.so.cache", "/etc/alternatives", "/etc/fonts", "/var/cache/fontconfig"] {
                    cmd.args(["--ro-bind-try", optional, optional]);
                }
                cmd.args(["--proc", "/proc", "--dev", "/dev", "--chdir", "/"])
                    .args(["--setenv", "GIO_USE_VFS", "local", "--unshare-all", "--die-with-parent"])
                    .arg("--bind")
                    .arg(work)
                    .arg("/tmp")
                    .arg("--ro-bind")
                    .arg(input)
                    .arg(&inner_input)
                    .arg("--")
                    .args(&program);
                cmd
            }
            None => {
                let mut cmd = Command::new(&program[0]);
                cmd.args(&program[1..]).current_dir(work).env("TMPDIR", work).env("GIO_USE_VFS", "local");
                cmd
            }
        };
        cmd.stdin(Stdio::null()).stdout(Stdio::null());
        // EXPLORADOR_THUMB_DEBUG=1 muestra la orden y los errores de cada generador.
        let debug = env::var_os("EXPLORADOR_THUMB_DEBUG").is_some();
        if debug {
            eprintln!("[miniaturas] {cmd:?}");
        } else {
            cmd.stderr(Stdio::null());
        }

        let Ok(mut child) = cmd.spawn() else { return Attempt::Transient };
        let deadline = Instant::now() + TIMEOUT;
        let output = work.join(OUTPUT_NAME);
        loop {
            match child.try_wait() {
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    if debug {
                        eprintln!("[miniaturas] tiempo agotado");
                    }
                    return Attempt::Failed;
                }
                // Terminó (o ya no se puede consultar su estado): decide el archivo generado.
                finished => {
                    let made = super::valid_png(&output);
                    if debug {
                        eprintln!("[miniaturas] salida {finished:?}, png válido: {made}");
                    }
                    return if made { Attempt::Made } else { Attempt::Failed };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;

    fn linux_has_svg_thumbnailer() -> bool {
        Path::new("/usr/share/thumbnailers/librsvg.thumbnailer").exists()
    }

    fn write_png(path: &Path, w: u32, h: u32) {
        image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30])).save(path).unwrap();
    }

    #[test]
    fn makes_and_reuses_a_thumbnail_for_an_image() {
        let tmp = TempDir::new("miniatura");
        let cache = tmp.0.join("cache");
        let photo = tmp.0.join("foto.png");
        write_png(&photo, 1200, 600);

        let first = thumbnail(&photo, &cache).unwrap().expect("una imagen tiene miniatura");
        let img = image::open(&first).unwrap();
        assert_eq!(img.width().max(img.height()), SIZE);
        let again = thumbnail(&photo, &cache).unwrap().unwrap();
        assert_eq!(first, again, "la segunda vez sale de la caché");
    }

    #[test]
    fn folders_empty_files_and_unknown_types_have_none() {
        let tmp = TempDir::new("sin-miniatura");
        let cache = tmp.0.join("cache");
        fs::write(tmp.0.join("vacio.png"), b"").unwrap();
        fs::write(tmp.0.join("datos.xyz123"), b"no es una imagen").unwrap();
        assert_eq!(thumbnail(&tmp.0, &cache).unwrap(), None);
        assert_eq!(thumbnail(&tmp.0.join("vacio.png"), &cache).unwrap(), None);
        assert_eq!(thumbnail(&tmp.0.join("datos.xyz123"), &cache).unwrap(), None);
    }

    #[test]
    fn broken_images_are_remembered_as_failed() {
        let tmp = TempDir::new("rota");
        let cache = tmp.0.join("cache");
        let broken = tmp.0.join("rota.jpg");
        fs::write(&broken, b"esto no es un jpeg").unwrap();
        assert_eq!(thumbnail(&broken, &cache).unwrap(), None);
        assert_eq!(fs::read_dir(cache.join("fail").join(FAIL_VERSION)).unwrap().count(), 1);
    }

    #[test]
    fn svg_with_a_wrong_extension_still_gets_a_thumbnail() {
        // Un SVG guardado como «.webp» (pasa en descargas de webs).
        let tmp = TempDir::new("disfrazado");
        let cache = tmp.0.join("cache");
        let file = tmp.0.join("icono.webp");
        fs::write(&file, r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24" fill="red"/></svg>"#).unwrap();
        let result = thumbnail(&file, &cache).unwrap();
        if cfg!(target_os = "linux") && linux_has_svg_thumbnailer() {
            assert!(result.is_some(), "el contenido SVG debe reconocerse aunque la extensión sea .webp");
        }
    }

    #[test]
    fn folder_previews_show_what_is_inside() {
        let tmp = TempDir::new("vista-carpeta");
        let cache = tmp.0.join("cache");
        let photos = tmp.0.join("fotos");
        fs::create_dir_all(&photos).unwrap();
        write_png(&photos.join("b.png"), 300, 200);
        write_png(&photos.join("a.png"), 200, 300);
        write_png(&photos.join("c.png"), 100, 100);
        fs::write(photos.join("notas.txt"), b"hola").unwrap();
        let preview = folder_preview(&photos, &cache).unwrap();
        assert!(preview.has_files);
        assert_eq!(preview.thumbnails.len(), 2, "como mucho dos miniaturas");
        // La primera es la de «a.png» (vertical), por orden de nombre.
        let first = image::open(&preview.thumbnails[0]).unwrap();
        assert!(first.height() > first.width());

        let docs = tmp.0.join("docs");
        fs::create_dir_all(docs.join("sub")).unwrap();
        fs::write(docs.join("carta.txt"), b"x").unwrap();
        assert_eq!(folder_preview(&docs, &cache).unwrap(), FolderPreview { thumbnails: vec![], has_files: true });

        let only_folders = tmp.0.join("vacia");
        fs::create_dir_all(only_folders.join("sub")).unwrap();
        assert_eq!(folder_preview(&only_folders, &cache).unwrap(), FolderPreview { thumbnails: vec![], has_files: false });
    }

    /// Diagnóstico manual: EXPLORADOR_THUMB_DEBUG=1 THUMB_FILES="a.svg:b.webp" cargo test diagnose -- --ignored --nocapture
    #[test]
    #[ignore]
    fn diagnose_files_from_env() {
        let tmp = TempDir::new("diagnostico");
        let files: Vec<String> = std::env::var("THUMB_FILES").unwrap_or_default().split(':').filter(|f| !f.is_empty()).map(String::from).collect();
        // THUMB_PARALLEL=1 las pide a la vez, como hace la interfaz.
        if std::env::var_os("THUMB_PARALLEL").is_some() {
            std::thread::scope(|scope| {
                for file in &files {
                    let cache = tmp.0.clone();
                    scope.spawn(move || eprintln!("{file} => {:?}", thumbnail(Path::new(file), &cache)));
                }
            });
        } else {
            for file in &files {
                eprintln!("{file} => {:?}", thumbnail(Path::new(file), &tmp.0));
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn parses_thumbnailer_files() {
        let parsed = linux::parse_thumbnailer(
            "[Thumbnailer Entry]\nTryExec=/bin/sh\nExec=/bin/sh -c \"echo %u\" %o\nMimeType=image/png;image/jpeg;\n",
        )
        .expect("entrada válida");
        assert_eq!(parsed.exec, ["/bin/sh", "-c", "echo %u", "%o"]);
        assert_eq!(parsed.mime_types, ["image/png", "image/jpeg"]);
        assert!(linux::parse_thumbnailer("[Thumbnailer Entry]\nTryExec=no-existe-xyz\nExec=x\nMimeType=a/b;\n").is_none());
    }
}

/// Carpeta de caché propia; se fija al arrancar la app.
pub struct ThumbCache(pub PathBuf);

impl ThumbCache {
    pub fn new(dir: PathBuf) -> Self {
        let _ = ROOT.set(dir.clone());
        ThumbCache(dir)
    }
}
