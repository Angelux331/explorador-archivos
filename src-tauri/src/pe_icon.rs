//! Icono incrustado en un programa de Windows (.exe, .dll, .scr…) leído
//! directamente del formato PE, sin depender del sistema: así los .exe tienen
//! su icono también en Linux. Se elige el grupo de iconos principal (el
//! primero, el que usa el Explorador) y dentro de él la imagen más grande.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use image::RgbaImage;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
/// Un recurso de icono razonable no pasa de esto (256×256 RGBA sin comprimir ≈ 270 KB).
const MAX_RESOURCE: u32 = 4 * 1024 * 1024;

struct Pe {
    file: File,
    sections: Vec<(u32, u32, u32)>, // dirección virtual, tamaño, posición en el archivo
    resources: u32,                 // posición en el archivo del directorio de recursos
}

impl Pe {
    fn open(path: &Path) -> Option<Pe> {
        let mut file = File::open(path).ok()?;
        let mut dos = [0u8; 64];
        file.read_exact(&mut dos).ok()?;
        if &dos[..2] != b"MZ" {
            return None;
        }
        let pe = u32::from_le_bytes(dos[60..64].try_into().ok()?) as u64;
        let mut head = [0u8; 24];
        file.seek(SeekFrom::Start(pe)).ok()?;
        file.read_exact(&mut head).ok()?;
        if &head[..4] != b"PE\0\0" {
            return None;
        }
        let sections = u16::from_le_bytes([head[6], head[7]]) as usize;
        let optional_size = u16::from_le_bytes([head[20], head[21]]) as usize;
        let mut optional = vec![0u8; optional_size];
        file.read_exact(&mut optional).ok()?;
        let (count_at, dirs_at) = match u16::from_le_bytes([*optional.first()?, *optional.get(1)?]) {
            0x10b => (92, 96),  // PE32
            0x20b => (108, 112), // PE32+
            _ => return None,
        };
        let count = u32::from_le_bytes(optional.get(count_at..count_at + 4)?.try_into().ok()?);
        if count <= 2 {
            return None;
        }
        let entry = dirs_at + 2 * 8; // directorio 2: recursos
        let resource_rva = u32::from_le_bytes(optional.get(entry..entry + 4)?.try_into().ok()?);
        if resource_rva == 0 || sections > 96 {
            return None;
        }
        let mut table = vec![0u8; sections * 40];
        file.read_exact(&mut table).ok()?;
        let sections: Vec<(u32, u32, u32)> = table
            .chunks_exact(40)
            .map(|s| {
                let u = |at: usize| u32::from_le_bytes(s[at..at + 4].try_into().unwrap());
                (u(12), u(8).max(u(16)), u(20))
            })
            .collect();
        let mut pe = Pe { file, sections, resources: 0 };
        pe.resources = pe.offset(resource_rva)?;
        Some(pe)
    }

    fn offset(&self, rva: u32) -> Option<u32> {
        self.sections
            .iter()
            .find(|(va, size, _)| rva >= *va && rva < va.saturating_add(*size))
            .map(|(va, _, raw)| rva - va + raw)
    }

    fn read(&mut self, at: u32, len: u32) -> Option<Vec<u8>> {
        if len > MAX_RESOURCE {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        self.file.seek(SeekFrom::Start(at as u64)).ok()?;
        self.file.read_exact(&mut buf).ok()?;
        Some(buf)
    }

    /// Entradas (id o nombre, desplazamiento) de un directorio de recursos, en
    /// su orden: primero las de nombre y luego las numéricas, de menor a mayor.
    fn entries(&mut self, dir: u32) -> Option<Vec<(u32, u32)>> {
        let head = self.read(self.resources + dir, 16)?;
        let n = u16::from_le_bytes([head[12], head[13]]) as u32 + u16::from_le_bytes([head[14], head[15]]) as u32;
        if n > 4096 {
            return None;
        }
        let raw = self.read(self.resources + dir + 16, n * 8)?;
        Some(
            raw.chunks_exact(8)
                .map(|e| (u32::from_le_bytes(e[..4].try_into().unwrap()), u32::from_le_bytes(e[4..].try_into().unwrap())))
                .collect(),
        )
    }

    /// Datos del primer idioma de un recurso: tipo → id → idioma → datos.
    fn data(&mut self, kind: u32, id: Option<u32>) -> Option<Vec<u8>> {
        const SUBDIR: u32 = 0x8000_0000;
        let (_, types) = self.entries(0)?.into_iter().find(|(name, _)| *name == kind)?;
        let names = self.entries(types & !SUBDIR)?;
        let (_, item) = match id {
            Some(id) => names.into_iter().find(|(name, _)| *name == id)?,
            None => names.into_iter().next()?,
        };
        let mut node = item;
        // Baja por los subdirectorios (idiomas) hasta una entrada de datos.
        for _ in 0..2 {
            if node & SUBDIR == 0 {
                break;
            }
            node = self.entries(node & !SUBDIR)?.first()?.1;
        }
        if node & SUBDIR != 0 {
            return None;
        }
        let entry = self.read(self.resources + node, 8)?;
        let rva = u32::from_le_bytes(entry[..4].try_into().ok()?);
        let size = u32::from_le_bytes(entry[4..8].try_into().ok()?);
        let at = self.offset(rva)?;
        self.read(at, size)
    }
}

/// El icono principal del programa, o None si no tiene o el archivo no es PE.
pub fn extract(path: &Path) -> Option<RgbaImage> {
    let mut pe = Pe::open(path)?;
    let group = pe.data(RT_GROUP_ICON, None)?;
    let count = u16::from_le_bytes([*group.get(4)?, *group.get(5)?]) as usize;
    // Entradas de 14 bytes: ancho, alto, colores, reservado, planos, bits, tamaño, id.
    let best = (0..count)
        .filter_map(|i| group.get(6 + i * 14..6 + (i + 1) * 14))
        .max_by_key(|e| {
            let side = if e[0] == 0 { 256 } else { e[0] as u32 };
            (side, u16::from_le_bytes([e[6], e[7]]))
        })?
        .to_vec();
    let id = u16::from_le_bytes([best[12], best[13]]) as u32;
    let data = pe.data(RT_ICON, Some(id))?;
    decode_icon_resource(&best, &data)
}

/// Un recurso RT_ICON es un PNG o un DIB sin cabecera de archivo: se envuelve
/// en un .ico de una sola imagen y lo decodifica el crate image.
fn decode_icon_resource(entry: &[u8], data: &[u8]) -> Option<RgbaImage> {
    if data.starts_with(b"\x89PNG") {
        return image::load_from_memory_with_format(data, image::ImageFormat::Png).ok().map(|i| i.to_rgba8());
    }
    let mut ico = Vec::with_capacity(22 + data.len());
    ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    ico.extend_from_slice(&entry[..8]); // ancho, alto, colores, reservado, planos, bits
    ico.extend_from_slice(&(data.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(data);
    image::load_from_memory_with_format(&ico, image::ImageFormat::Ico).ok().map(|i| i.to_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;

    /// Un PE mínimo con un grupo de iconos que apunta a un PNG de 48×48.
    fn tiny_exe(path: &Path) {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(48, 48, image::Rgba([0, 120, 212, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let section_raw = 0x200u32;
        let va = 0x1000u32;
        // Recursos: raíz (2 tipos) → por tipo (1 id) → por id (1 idioma) → datos.
        let mut rsrc = vec![0u8; 0x200];
        let dir = |buf: &mut Vec<u8>, at: usize, entries: &[(u32, u32)]| {
            buf[at + 14..at + 16].copy_from_slice(&(entries.len() as u16).to_le_bytes());
            for (i, (name, off)) in entries.iter().enumerate() {
                let e = at + 16 + i * 8;
                buf[e..e + 4].copy_from_slice(&name.to_le_bytes());
                buf[e + 4..e + 8].copy_from_slice(&off.to_le_bytes());
            }
        };
        const S: u32 = 0x8000_0000;
        dir(&mut rsrc, 0x00, &[(RT_ICON, S | 0x30), (RT_GROUP_ICON, S | 0x48)]);
        dir(&mut rsrc, 0x30, &[(1, S | 0x60)]);
        dir(&mut rsrc, 0x48, &[(1, S | 0x78)]);
        dir(&mut rsrc, 0x60, &[(0x409, 0x90)]);
        dir(&mut rsrc, 0x78, &[(0x409, 0xa0)]);
        let group_at = 0xb0usize;
        let mut group = vec![0, 0, 1, 0, 1, 0, 48, 48, 0, 0, 1, 0, 32, 0];
        group.extend_from_slice(&(png.len() as u32).to_le_bytes());
        group.extend_from_slice(&1u16.to_le_bytes());
        rsrc[group_at..group_at + group.len()].copy_from_slice(&group);
        let png_at = 0x100usize;
        rsrc.resize(png_at + png.len(), 0);
        rsrc[png_at..].copy_from_slice(&png);
        let data_entry = |buf: &mut Vec<u8>, at: usize, rva: u32, size: u32| {
            buf[at..at + 4].copy_from_slice(&rva.to_le_bytes());
            buf[at + 4..at + 8].copy_from_slice(&size.to_le_bytes());
        };
        data_entry(&mut rsrc, 0x90, va + png_at as u32, png.len() as u32);
        data_entry(&mut rsrc, 0xa0, va + group_at as u32, group.len() as u32);

        let mut exe = vec![0u8; section_raw as usize];
        exe[..2].copy_from_slice(b"MZ");
        exe[60..64].copy_from_slice(&0x40u32.to_le_bytes());
        exe[0x40..0x44].copy_from_slice(b"PE\0\0");
        exe[0x46..0x48].copy_from_slice(&1u16.to_le_bytes()); // una sección
        exe[0x54..0x56].copy_from_slice(&224u16.to_le_bytes()); // cabecera opcional PE32
        let opt = 0x58;
        exe[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
        exe[opt + 92..opt + 96].copy_from_slice(&16u32.to_le_bytes());
        exe[opt + 96 + 16..opt + 96 + 20].copy_from_slice(&va.to_le_bytes());
        exe[opt + 96 + 20..opt + 96 + 24].copy_from_slice(&(rsrc.len() as u32).to_le_bytes());
        let sec = opt + 224;
        exe[sec..sec + 5].copy_from_slice(b".rsrc");
        exe[sec + 8..sec + 12].copy_from_slice(&(rsrc.len() as u32).to_le_bytes());
        exe[sec + 12..sec + 16].copy_from_slice(&va.to_le_bytes());
        exe[sec + 16..sec + 20].copy_from_slice(&(rsrc.len() as u32).to_le_bytes());
        exe[sec + 20..sec + 24].copy_from_slice(&section_raw.to_le_bytes());
        exe.extend_from_slice(&rsrc);
        std::fs::write(path, exe).unwrap();
    }

    #[test]
    fn reads_the_icon_of_a_program() {
        let tmp = TempDir::new("pe-icono");
        let exe = tmp.0.join("programa.exe");
        tiny_exe(&exe);
        let icon = extract(&exe).expect("el programa tiene icono");
        assert_eq!((icon.width(), icon.height()), (48, 48));
        assert_eq!(icon.get_pixel(10, 10).0, [0, 120, 212, 255]);
    }

    #[test]
    fn non_programs_have_no_icon() {
        let tmp = TempDir::new("pe-no");
        let file = tmp.0.join("falso.exe");
        std::fs::write(&file, b"MZ esto no es un programa").unwrap();
        assert!(extract(&file).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn real_windows_programs_have_icons() {
        let notepad = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap()).join("explorer.exe");
        let icon = extract(&notepad).expect("explorer.exe tiene icono");
        assert!(icon.width() >= 32);
    }
}
