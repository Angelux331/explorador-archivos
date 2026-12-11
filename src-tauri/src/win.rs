//! Integración con el Shell de Windows.
//!
//! - Miniaturas e iconos con `IShellItemImageFactory`: lo mismo que pinta el
//!   Explorador (vídeo, PDF, Office, fotos HEIC si hay códec, y el icono propio
//!   de cada programa, acceso directo o instalador).
//! - «Abrir con» con `SHAssocEnumHandlers` y el diálogo de Windows para elegir
//!   otra aplicación (`SHOpenWithDialog`, que incluye «Usar siempre»).
//! - Fondo de pantalla (`SystemParametersInfoW`) y Compartir (la hoja de
//!   Windows, `DataTransferManager`).

use std::{
    ffi::{OsStr, c_void},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::Mutex,
};

use image::RgbaImage;
use windows::{
    ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager},
    Foundation::TypedEventHandler,
    Storage::{
        IStorageItem, StorageFile,
    },
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND, SIZE},
        Graphics::Gdi::{
            BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits, GetObjectW,
            HBITMAP, ReleaseDC,
        },
        System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree,
            CoUninitialize, IDataObject,
        },
        UI::{
            Shell::{
                ASSOC_FILTER, ASSOC_FILTER_NONE, ASSOC_FILTER_RECOMMENDED, ASSOCF_NONE, ASSOCSTR_EXECUTABLE,
                AssocQueryStringW, BHID_DataObject, IAssocHandler, IDataTransferManagerInterop, IShellItemImageFactory,
                ILCreateFromPathW, ILFree, OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OAIF_REGISTER_EXT, OPENASINFO,
                SHAssocEnumHandlers, SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists, SHDefExtractIconW,
                SHLoadIndirectString, SHMultiFileProperties, SHOP_FILEPATH, SHObjectProperties, SHOpenWithDialog, SIIGBF, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
            },
            WindowsAndMessaging::{
                DestroyIcon, GetIconInfo, HICON, ICONINFO, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
                SystemParametersInfoW,
            },
        },
    },
    core::{AgileReference, HSTRING, Interface, PCWSTR, PWSTR, Ref},
};

use windows_collections::IIterable;

use crate::{apps::AppInfo, error::AppError};

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// COM inicializado en este hilo mientras vive el valor (los hilos de tareas
/// bloqueantes se reutilizan, así que se libera al terminar cada llamada).
struct Com(bool);

impl Com {
    fn init() -> Self {
        // S_FALSE (ya estaba inicializado) también cuenta y también se libera.
        Com(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

/// Cadena devuelta por el Shell (reservada con CoTaskMemAlloc): se copia y se libera.
fn take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = unsafe { p.to_string() }.unwrap_or_default();
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    s
}

// --- miniaturas e iconos -------------------------------------------------------

/// Miniatura del contenido (`icon == false`) o icono propio del archivo
/// (`icon == true`), en RGBA y con su proporción, como mucho de `size` px.
pub fn shell_image(path: &Path, size: u32, icon: bool) -> Option<RgbaImage> {
    let _com = Com::init();
    let w = wide(path.as_os_str());
    let factory: IShellItemImageFactory = unsafe { SHCreateItemFromParsingName(PCWSTR(w.as_ptr()), None) }.ok()?;
    let flags: SIIGBF = if icon { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY };
    let side = size as i32;
    let bitmap = unsafe { factory.GetImage(SIZE { cx: side, cy: side }, flags) }.ok()?;
    let image = unsafe { bitmap_to_rgba(bitmap) };
    unsafe {
        let _ = DeleteObject(bitmap.into());
    }
    image
}

/// Píxeles de un HBITMAP de 32 bits. El Shell lo entrega con alfa
/// premultiplicado (iconos) o sin alfa (miniaturas de fotos, todo a 0).
unsafe fn bitmap_to_rgba(bitmap: HBITMAP) -> Option<RgbaImage> {
    let mut bm = BITMAP::default();
    let got = unsafe {
        GetObjectW(bitmap.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut bm as *mut BITMAP as *mut c_void))
    };
    if got == 0 || bm.bmWidth <= 0 || bm.bmHeight == 0 {
        return None;
    }
    let (width, height) = (bm.bmWidth, bm.bmHeight.abs());
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // de arriba abajo
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let lines = unsafe {
        let dc = GetDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        ReleaseDC(None, dc);
        lines
    };
    if lines == 0 {
        return None;
    }
    Some(rgba_from_bgra(width as u32, height as u32, pixels))
}

/// BGRA de GDI a RGBA normal: sin alfa → opaco; con alfa premultiplicado → se divide.
fn rgba_from_bgra(width: u32, height: u32, mut px: Vec<u8>) -> RgbaImage {
    let no_alpha = px.chunks_exact(4).all(|p| p[3] == 0);
    let premultiplied = !no_alpha && px.chunks_exact(4).all(|p| p[0].max(p[1]).max(p[2]) <= p[3]);
    for p in px.chunks_exact_mut(4) {
        p.swap(0, 2);
        if no_alpha {
            p[3] = 255;
        } else if premultiplied && p[3] > 0 && p[3] < 255 {
            let a = p[3] as u32;
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    RgbaImage::from_raw(width, height, px).expect("tamaño de búfer correcto")
}

/// Icono de un recurso (`archivo.exe,índice`) como imagen RGBA.
fn extract_icon(file: &str, index: i32, size: u32) -> Option<RgbaImage> {
    let w = wide(OsStr::new(file));
    let mut icon = HICON::default();
    let hr = unsafe { SHDefExtractIconW(PCWSTR(w.as_ptr()), index, 0, Some(&mut icon), None, size) };
    if hr.is_err() || icon.is_invalid() {
        return None;
    }
    let mut info = ICONINFO::default();
    let image = unsafe {
        let image = GetIconInfo(icon, &mut info).ok().and_then(|_| bitmap_to_rgba(info.hbmColor));
        if !info.hbmColor.is_invalid() {
            let _ = DeleteObject(info.hbmColor.into());
        }
        if !info.hbmMask.is_invalid() {
            let _ = DeleteObject(info.hbmMask.into());
        }
        let _ = DestroyIcon(icon);
        image
    };
    image
}

// --- «Abrir con» --------------------------------------------------------------------

fn handlers(ext: &str, filter: ASSOC_FILTER) -> Vec<IAssocHandler> {
    let w = wide(OsStr::new(ext));
    let Ok(list) = (unsafe { SHAssocEnumHandlers(PCWSTR(w.as_ptr()), filter) }) else { return Vec::new() };
    let mut out = Vec::new();
    loop {
        let mut slot = [None];
        let mut fetched = 0u32;
        if unsafe { list.Next(&mut slot, Some(&mut fetched)) }.is_err() || fetched == 0 {
            break;
        }
        if let Some(handler) = slot[0].take() {
            out.push(handler);
        }
    }
    out
}

fn dotted_extension(path: &Path) -> Option<String> {
    path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
}

/// Programa que abre hoy esa extensión (para marcar «predeterminada»).
pub fn default_executable(ext: &str) -> Option<String> {
    let w = wide(OsStr::new(ext));
    let mut len = 0u32;
    unsafe {
        let _ = AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, PCWSTR(w.as_ptr()), PCWSTR::null(), None, &mut len);
    }
    if len == 0 {
        return None;
    }
    let mut buf = vec![0u16; len as usize];
    let hr = unsafe {
        AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, PCWSTR(w.as_ptr()), PCWSTR::null(), Some(PWSTR(buf.as_mut_ptr())), &mut len)
    };
    if hr.is_err() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// Aplicaciones recomendadas para todos los archivos elegidos (las del
/// submenú «Abrir con» del Explorador), con la predeterminada primero.
pub fn apps_for(paths: &[PathBuf]) -> Result<Vec<AppInfo>, AppError> {
    let _com = Com::init();
    let mut exts: Vec<String> = paths.iter().filter_map(|p| dotted_extension(p)).collect();
    if exts.len() != paths.len() || exts.is_empty() {
        return Ok(Vec::new());
    }
    exts.sort();
    exts.dedup();
    let mut apps: Vec<AppInfo> = Vec::new();
    for (i, ext) in exts.iter().enumerate() {
        let default = default_executable(ext).map(|e| e.to_lowercase());
        let found: Vec<AppInfo> = handlers(ext, ASSOC_FILTER_RECOMMENDED)
            .iter()
            .filter_map(|h| {
                let id = take(unsafe { h.GetName() }.ok()?);
                let name = take(unsafe { h.GetUIName() }.ok()?);
                if id.is_empty() || name.is_empty() {
                    return None;
                }
                let is_default = default.as_deref() == Some(id.to_lowercase().as_str());
                Some(AppInfo { icon: handler_icon(h), id, name, is_default })
            })
            .collect();
        apps = if i == 0 { found } else { apps.into_iter().filter(|a| found.iter().any(|f| f.id == a.id)).collect() };
    }
    apps.sort_by_key(|a| !a.is_default);
    apps.dedup_by(|a, b| a.id == b.id);
    Ok(apps)
}

/// Icono de 32 px de una aplicación, guardado como PNG en la caché.
fn handler_icon(handler: &IAssocHandler) -> Option<String> {
    let mut raw = PWSTR::null();
    let mut index = 0i32;
    unsafe { handler.GetIconLocation(&mut raw, &mut index) }.ok()?;
    let location = take(raw);
    if location.is_empty() {
        return None;
    }
    let dir = crate::thumbs::cache_root()?.join("apps");
    let target = dir.join(format!("{:x}.png", md5::compute(format!("{location},{index}"))));
    if target.is_file() {
        return Some(target.to_string_lossy().into_owned());
    }
    let image = if location.starts_with('@') {
        // Aplicaciones de la Tienda: «@{Paquete?ms-resource://…}» apunta a un PNG del paquete.
        let w = wide(OsStr::new(&location));
        let mut buf = vec![0u16; 1024];
        unsafe { SHLoadIndirectString(PCWSTR(w.as_ptr()), &mut buf, None) }.ok()?;
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let file = String::from_utf16_lossy(&buf[..end]);
        image::open(&file).ok()?.thumbnail(32, 32).to_rgba8()
    } else {
        let file = expand_env(&location);
        let lower = file.to_lowercase();
        if lower.ends_with(".png") || lower.ends_with(".ico") {
            image::open(&file).ok()?.thumbnail(32, 32).to_rgba8()
        } else {
            extract_icon(&file, index, 32)?
        }
    };
    std::fs::create_dir_all(&dir).ok()?;
    image.save_with_format(&target, image::ImageFormat::Png).ok()?;
    Some(target.to_string_lossy().into_owned())
}

/// Sustituye `%VARIABLE%` por su valor (las rutas de iconos del registro las usan).
fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let Some(len) = rest[start + 1..].find('%') else { break };
        let name = &rest[start + 1..start + 1 + len];
        out.push_str(&rest[..start]);
        match std::env::var(name) {
            Ok(value) if !name.is_empty() => out.push_str(&value),
            _ => out.push_str(&rest[start..start + len + 2]),
        }
        rest = &rest[start + len + 2..];
    }
    out.push_str(rest);
    out
}

/// Abre los archivos con la aplicación elegida (el id es el de `apps_for`).
pub fn open_with(app_id: &str, paths: &[PathBuf]) -> Result<(), AppError> {
    let _com = Com::init();
    let ext = paths.first().and_then(|p| dotted_extension(p)).ok_or_else(|| AppError::Io("No hay archivos que abrir.".into()))?;
    let handler = handlers(&ext, ASSOC_FILTER_NONE)
        .into_iter()
        .find(|h| unsafe { h.GetName() }.ok().map(take).is_some_and(|name| name.eq_ignore_ascii_case(app_id)))
        .ok_or_else(|| AppError::Io("Esa aplicación ya no está disponible para este tipo de archivo.".into()))?;
    let data = data_object(paths)?;
    unsafe { handler.Invoke(&data) }.map_err(|e| AppError::Io(format!("No se pudo abrir con esa aplicación: {}", e.message())))
}

/// Arrastra los archivos con el arrastre del Shell: la misma miniatura y el mismo
/// contador que el Explorador, y lo entiende cualquier aplicación. Bloquea hasta
/// que se suelta; se llama en el hilo de la ventana, que ya tiene OLE iniciado.
pub fn drag_files(hwnd: isize, paths: &[PathBuf]) -> Result<(), AppError> {
    use windows::Win32::System::Ole::{DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, IDropSource};
    use windows::Win32::UI::Shell::SHDoDragDrop;
    let data = data_object(paths)?;
    let effects = DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK;
    unsafe { SHDoDragDrop(Some(HWND(hwnd as _)), &data, None::<&IDropSource>, effects) }
        .map(|_| ())
        .map_err(|e| AppError::Io(e.message()))
}

/// Ctrl y Mayús, pulsadas ahora mismo (al soltar algo en la ventana).
pub fn modifier_keys() -> (bool, bool) {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_SHIFT};
    let down = |vk: i32| (unsafe { GetAsyncKeyState(vk) } as u16) & 0x8000 != 0;
    (down(VK_CONTROL.0 as i32), down(VK_SHIFT.0 as i32))
}

/// Los archivos como un IDataObject del Shell (lo que reciben los manejadores).
fn data_object(paths: &[PathBuf]) -> Result<IDataObject, AppError> {
    let pidls: Vec<_> = paths.iter().map(|p| unsafe { ILCreateFromPathW(PCWSTR(wide(p.as_os_str()).as_ptr())) }).collect();
    let result = (|| {
        if pidls.iter().any(|p| p.is_null()) {
            return Err(AppError::Io("No se encontró alguno de los archivos.".into()));
        }
        let consts: Vec<_> = pidls.iter().map(|p| *p as *const _).collect();
        let array = unsafe { SHCreateShellItemArrayFromIDLists(&consts) }.map_err(|e| AppError::Io(e.message()))?;
        unsafe { array.BindToHandler::<_, IDataObject>(None, &BHID_DataObject) }.map_err(|e| AppError::Io(e.message()))
    })();
    for pidl in pidls {
        if !pidl.is_null() {
            unsafe { ILFree(Some(pidl)) };
        }
    }
    result
}

/// El diálogo de Windows «¿Cómo quieres abrir este archivo?», con todas las
/// aplicaciones y la casilla para usarla siempre; abre el archivo al aceptar.
pub fn open_with_dialog(owner: Option<HWND>, path: &Path) -> Result<(), AppError> {
    let _com = Com::init();
    let w = wide(path.as_os_str());
    let info = OPENASINFO {
        pcszFile: PCWSTR(w.as_ptr()),
        pcszClass: PCWSTR::null(),
        oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC,
    };
    match unsafe { SHOpenWithDialog(owner, &info) } {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_CANCELLED.to_hresult() => Ok(()),
        Err(e) => Err(AppError::Io(format!("No se pudo mostrar el diálogo «Abrir con»: {}", e.message()))),
    }
}

/// La ventana de Propiedades de Windows (pestañas General, Seguridad, Detalles…).
/// Windows la abre en su propio hilo y vuelve enseguida; para varios elementos
/// muestra la hoja combinada, como el Explorador.
pub fn show_properties(owner: Option<HWND>, paths: &[PathBuf]) -> Result<(), AppError> {
    let _com = Com::init();
    match paths {
        [] => Ok(()),
        [one] => {
            let w = wide(one.as_os_str());
            if unsafe { SHObjectProperties(owner, SHOP_FILEPATH, PCWSTR(w.as_ptr()), PCWSTR::null()) }.as_bool() {
                Ok(())
            } else {
                Err(AppError::Io("Windows no pudo abrir sus Propiedades para este elemento.".into()))
            }
        }
        many => {
            let data = data_object(many)?;
            unsafe { SHMultiFileProperties(&data, 0) }
                .map_err(|e| AppError::Io(format!("Windows no pudo abrir sus Propiedades: {}", e.message())))
        }
    }
}

// --- fondo de pantalla -----------------------------------------------------------------

pub fn set_wallpaper(image: &Path) -> Result<(), AppError> {
    let mut w = wide(image.as_os_str());
    unsafe {
        SystemParametersInfoW(
            SPI_SETDESKWALLPAPER,
            0,
            Some(w.as_mut_ptr() as *mut c_void),
            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
        )
    }
    .map_err(|e| AppError::Io(format!("Windows no pudo cambiar el fondo: {}", e.message())))
}

// --- compartir -----------------------------------------------------------------------------

/// Manejador de DataRequested registrado en la ventana: se sustituye en cada uso.
static SHARE_TOKEN: Mutex<Option<i64>> = Mutex::new(None);

/// Archivos listos para Compartir; la referencia ágil permite pasarlos al hilo de la ventana.
pub type ShareItems = AgileReference<IIterable<IStorageItem>>;

/// Prepara los archivos (fuera del hilo de la ventana: la API es asíncrona).
pub fn share_items(paths: &[PathBuf]) -> Result<ShareItems, AppError> {
    let _com = Com::init();
    let mut items = Vec::new();
    for path in paths {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))
            .and_then(|op| op.join())
            .map_err(|e| AppError::Io(format!("No se puede compartir «{}»: {}", path.display(), e.message())))?;
        items.push(Some(file.cast::<IStorageItem>().map_err(|e| AppError::Io(e.message()))?));
    }
    AgileReference::new(&IIterable::from(items)).map_err(|e| AppError::Io(e.message()))
}

/// Muestra la hoja Compartir de Windows. Debe llamarse en el hilo de la ventana.
pub fn show_share(window: HWND, items: ShareItems, title: String) -> Result<(), AppError> {
    let fail = |e: windows::core::Error| AppError::Io(format!("No se pudo abrir Compartir: {}", e.message()));
    let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>().map_err(fail)?;
    let manager: DataTransferManager = unsafe { interop.GetForWindow(window) }.map_err(fail)?;
    let mut token = SHARE_TOKEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = token.take() {
        let _ = manager.RemoveDataRequested(old);
    }
    let handler = TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(
        move |_, args: Ref<DataRequestedEventArgs>| {
            if let Some(args) = args.as_ref() {
                let data = args.Request()?.Data()?;
                data.Properties()?.SetTitle(&HSTRING::from(title.as_str()))?;
                data.SetStorageItemsReadOnly(&items.resolve()?)?;
            }
            Ok(())
        },
    );
    *token = Some(manager.DataRequested(&handler).map_err(fail)?);
    unsafe { interop.ShowShareUIForWindow(window) }.map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premultiplied_and_alpha_less_pixels_are_fixed() {
        // Un píxel sin alfa (miniatura de foto) queda opaco.
        let img = rgba_from_bgra(1, 1, vec![10, 20, 30, 0]);
        assert_eq!(img.get_pixel(0, 0).0, [30, 20, 10, 255]);
        // Alfa premultiplicado: 50 % de un rojo puro (B,G,R,A = 0,0,128,128) → rojo pleno al 50 %.
        let img = rgba_from_bgra(2, 1, vec![0, 0, 128, 128, 0, 0, 0, 255]);
        assert_eq!(img.get_pixel(0, 0).0, [255, 0, 0, 128]);
    }

    #[test]
    fn expands_environment_variables() {
        let windir = std::env::var("SystemRoot").unwrap();
        assert_eq!(expand_env("%SystemRoot%\\x.dll"), format!("{windir}\\x.dll"));
        assert_eq!(expand_env("100%"), "100%");
        assert_eq!(expand_env("%NO_EXISTE_XYZ%\\a"), "%NO_EXISTE_XYZ%\\a");
    }

    #[test]
    fn notepad_has_an_icon_and_text_files_have_apps() {
        let notepad = PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("notepad.exe");
        let icon = shell_image(&notepad, 64, true).expect("el Bloc de notas tiene icono");
        assert!(icon.width() > 0 && icon.pixels().any(|p| p.0[3] > 0));
        let apps = apps_for(&[PathBuf::from("C:\\x\\nota.txt")]).unwrap();
        assert!(!apps.is_empty(), "algún programa abre .txt");
    }
}
