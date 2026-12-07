//! Girar imágenes 90° de verdad, guardando el archivo en su mismo formato.
//!
//! Se conserva el perfil de color y los metadatos EXIF (cámara, fecha, GPS…);
//! la etiqueta de orientación se pone a «normal» porque los píxeles ya quedan
//! girados. JPEG se vuelve a codificar con calidad 95; PNG, BMP y WebP sin pérdida.

use std::{
    fs::{self, File},
    io::{BufWriter, Cursor},
    path::{Path, PathBuf},
};

use image::{DynamicImage, ImageDecoder, ImageEncoder, ImageFormat, ImageReader};

use crate::error::AppError;

pub const ROTATABLE: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp"];

fn extension(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Pone a 1 (normal) la etiqueta Orientation (0x0112) del bloque EXIF.
/// Acepta el bloque con o sin el prefijo «Exif\0\0» y lo devuelve sin él.
pub fn reset_orientation(mut exif: Vec<u8>) -> Vec<u8> {
    if exif.starts_with(b"Exif\0\0") {
        exif.drain(..6);
    }
    let little = match exif.get(..2) {
        Some(b"II") => true,
        Some(b"MM") => false,
        _ => return exif,
    };
    let read16 = |b: &[u8], at: usize| -> Option<u16> {
        let s: [u8; 2] = b.get(at..at + 2)?.try_into().ok()?;
        Some(if little { u16::from_le_bytes(s) } else { u16::from_be_bytes(s) })
    };
    let read32 = |b: &[u8], at: usize| -> Option<u32> {
        let s: [u8; 4] = b.get(at..at + 4)?.try_into().ok()?;
        Some(if little { u32::from_le_bytes(s) } else { u32::from_be_bytes(s) })
    };
    let Some(ifd) = read32(&exif, 4).map(|o| o as usize) else { return exif };
    let Some(count) = read16(&exif, ifd) else { return exif };
    for i in 0..count as usize {
        let entry = ifd + 2 + i * 12;
        if read16(&exif, entry) == Some(0x0112) {
            let one = if little { 1u16.to_le_bytes() } else { 1u16.to_be_bytes() };
            if let Some(slot) = exif.get_mut(entry + 8..entry + 10) {
                slot.copy_from_slice(&one);
            }
            break;
        }
    }
    exif
}

fn rotate_one(path: &Path, clockwise: bool) -> Result<(), AppError> {
    let ext = extension(path);
    if !ROTATABLE.contains(&ext.as_str()) {
        return Err(AppError::Io(format!(
            "«{}» no se puede girar: solo se admiten JPG, PNG, WebP y BMP.",
            path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        )));
    }
    let meta = fs::metadata(path).map_err(|e| AppError::from_io(e, path))?;
    let bytes = fs::read(path).map_err(|e| AppError::from_io(e, path))?;
    let broken = |e: image::ImageError| AppError::Io(format!("No se pudo girar «{}»: {e}", path.display()));

    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().map_err(|e| AppError::from_io(e, path))?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let format = reader.format().ok_or_else(|| match crate::sniff::sniff(path) {
        // Pasa con descargas de webs: un dibujo SVG guardado con extensión de foto.
        Some(("image/svg+xml", _)) => AppError::Io(format!(
            "«{name}» tiene extensión .{ext} pero en realidad es un dibujo SVG, y los SVG no se pueden girar."
        )),
        _ => AppError::Io(format!("«{name}» no es una imagen que se pueda leer (formato desconocido o archivo dañado).")),
    })?;
    let mut decoder = reader.into_decoder().map_err(broken)?;
    let orientation = decoder.orientation().map_err(broken)?;
    let exif = decoder.exif_metadata().ok().flatten().map(reset_orientation);
    let icc = decoder.icc_profile().ok().flatten();
    let mut img = DynamicImage::from_decoder(decoder).map_err(broken)?;
    img.apply_orientation(orientation);
    let img = if clockwise { img.rotate90() } else { img.rotate270() };

    // Se escribe a un archivo temporal en la misma carpeta y se sustituye de golpe:
    // si algo falla a mitad, el original queda intacto.
    let temp = path.with_file_name(format!(
        ".{}.girando",
        path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    ));
    let result = (|| -> image::ImageResult<()> {
        let mut out = BufWriter::new(File::create(&temp)?);
        let with_metadata = |encoder: &mut dyn ImageEncoderMeta| {
            if let Some(exif) = &exif {
                encoder.exif(exif.clone());
            }
            if let Some(icc) = &icc {
                encoder.icc(icc.clone());
            }
        };
        match format {
            ImageFormat::Jpeg => {
                let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95);
                with_metadata(&mut encoder);
                // JPEG no admite transparencia.
                let flat = if img.color().has_alpha() { DynamicImage::ImageRgb8(img.to_rgb8()) } else { img.clone() };
                flat.write_with_encoder(encoder)?;
            }
            ImageFormat::Png => {
                let mut encoder = image::codecs::png::PngEncoder::new(&mut out);
                with_metadata(&mut encoder);
                img.write_with_encoder(encoder)?;
            }
            ImageFormat::WebP => {
                let mut encoder = image::codecs::webp::WebPEncoder::new_lossless(&mut out);
                with_metadata(&mut encoder);
                img.write_with_encoder(encoder)?;
            }
            _ => img.write_to(&mut out, format)?,
        }
        drop(out);
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&temp);
        return Err(broken(e));
    }
    let _ = fs::set_permissions(&temp, meta.permissions());
    fs::rename(&temp, path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        AppError::from_io(e, path)
    })
}

/// Adaptador para fijar metadatos en cualquier codificador sin repetir código.
trait ImageEncoderMeta {
    fn exif(&mut self, exif: Vec<u8>);
    fn icc(&mut self, icc: Vec<u8>);
}

impl<T: ImageEncoder> ImageEncoderMeta for T {
    fn exif(&mut self, exif: Vec<u8>) {
        let _ = self.set_exif_metadata(exif);
    }
    fn icc(&mut self, icc: Vec<u8>) {
        let _ = self.set_icc_profile(icc);
    }
}

pub fn rotate(paths: &[String], clockwise: bool) -> Result<(), AppError> {
    for raw in paths {
        let path = PathBuf::from(raw);
        if !path.is_absolute() {
            return Err(AppError::InvalidPath(raw.clone()));
        }
        rotate_one(&path, clockwise)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::tests::TempDir;

    #[test]
    fn rotates_png_both_ways() {
        let tmp = TempDir::new("girar");
        let file = tmp.0.join("ancha.png");
        let mut img = image::RgbImage::new(4, 2);
        img.put_pixel(0, 0, image::Rgb([255, 0, 0])); // esquina superior izquierda roja
        img.save(&file).unwrap();

        rotate(&[file.to_string_lossy().into()], true).unwrap();
        let turned = image::open(&file).unwrap().to_rgb8();
        assert_eq!((turned.width(), turned.height()), (2, 4));
        // Girada a la derecha, la esquina roja pasa a la superior derecha.
        assert_eq!(turned.get_pixel(1, 0), &image::Rgb([255, 0, 0]));

        rotate(&[file.to_string_lossy().into()], false).unwrap();
        let back = image::open(&file).unwrap().to_rgb8();
        assert_eq!((back.width(), back.height()), (4, 2));
        assert_eq!(back.get_pixel(0, 0), &image::Rgb([255, 0, 0]));
        assert!(!tmp.0.join(".ancha.png.girando").exists());
    }

    #[test]
    fn rotates_jpeg() {
        let tmp = TempDir::new("girar-jpg");
        let file = tmp.0.join("foto.jpg");
        image::RgbImage::from_pixel(8, 4, image::Rgb([10, 200, 30])).save(&file).unwrap();
        rotate(&[file.to_string_lossy().into()], true).unwrap();
        let turned = image::open(&file).unwrap();
        assert_eq!((turned.width(), turned.height()), (4, 8));
    }

    /// Diagnóstico manual: ROTATE_FILES="a.webp:b.jpg" cargo test diagnose_rotate -- --ignored --nocapture
    #[test]
    #[ignore]
    fn diagnose_rotate() {
        for file in std::env::var("ROTATE_FILES").unwrap_or_default().split(':').filter(|f| !f.is_empty()) {
            eprintln!("{file} => {:?}", rotate(&[file.to_string()], true));
        }
    }

    #[test]
    fn explains_svg_disguised_as_webp() {
        let tmp = TempDir::new("girar-disfrazado");
        let file = tmp.0.join("icono.webp");
        fs::write(&file, "<svg xmlns=\"http://www.w3.org/2000/svg\"/>").unwrap();
        let message = rotate(&[file.to_string_lossy().into()], true).unwrap_err().to_string();
        assert!(message.contains("SVG"), "{message}");
    }

    #[test]
    fn refuses_unsupported_formats() {
        let tmp = TempDir::new("girar-no");
        let file = tmp.0.join("dibujo.svg");
        fs::write(&file, "<svg/>").unwrap();
        assert!(rotate(&[file.to_string_lossy().into()], true).is_err());
    }

    #[test]
    fn exif_orientation_is_reset() {
        // Cabecera TIFF «II», IFD en 8, una entrada: Orientation (0x0112), SHORT, 1, valor 6.
        let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0".to_vec();
        exif = reset_orientation(exif);
        assert!(exif.starts_with(b"II"));
        assert_eq!(&exif[18..20], &[1, 0]);
    }
}
