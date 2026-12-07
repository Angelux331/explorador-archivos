//! Tipo real de un archivo según su contenido, no su extensión. Hay archivos
//! con la extensión equivocada (p. ej. un SVG guardado como «.webp»); fiarse
//! del nombre hace que el generador de miniaturas equivocado se cuelgue.

use std::{fs::File, io::Read, path::Path};

/// Tipo MIME y extensión típica deducidos de los primeros bytes, si se reconocen.
pub fn sniff(path: &Path) -> Option<(&'static str, &'static str)> {
    let mut head = [0u8; 512];
    let read = File::open(path).ok()?.read(&mut head).ok()?;
    sniff_bytes(&head[..read])
}

pub fn sniff_bytes(head: &[u8]) -> Option<(&'static str, &'static str)> {
    let starts = |magic: &[u8]| head.starts_with(magic);
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Some(("image/png", "png"));
    }
    if starts(b"\xff\xd8\xff") {
        return Some(("image/jpeg", "jpg"));
    }
    if starts(b"GIF87a") || starts(b"GIF89a") {
        return Some(("image/gif", "gif"));
    }
    if starts(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
        return Some(("image/webp", "webp"));
    }
    if starts(b"%PDF-") {
        return Some(("application/pdf", "pdf"));
    }
    if starts(b"BM") && head.len() > 14 {
        return Some(("image/bmp", "bmp"));
    }
    if starts(b"\x00\x00\x01\x00") {
        return Some(("image/vnd.microsoft.icon", "ico"));
    }
    match head.get(4..12) {
        Some(b"ftypheic") | Some(b"ftypheix") | Some(b"ftypmif1") => return Some(("image/heif", "heic")),
        Some(b"ftypavif") => return Some(("image/avif", "avif")),
        _ => {}
    }
    // SVG: texto (con o sin BOM y declaración XML) cuyo primer elemento es <svg.
    let text = String::from_utf8_lossy(head);
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if trimmed.starts_with("<svg") || ((trimmed.starts_with("<?xml") || trimmed.starts_with("<!DOCTYPE svg")) && trimmed.contains("<svg")) {
        return Some(("image/svg+xml", "svg"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_common_formats_by_content() {
        assert_eq!(sniff_bytes(b"\x89PNG\r\n\x1a\n...."), Some(("image/png", "png")));
        assert_eq!(sniff_bytes(b"RIFF\x10\0\0\0WEBPVP8 "), Some(("image/webp", "webp")));
        assert_eq!(sniff_bytes(b"%PDF-1.7"), Some(("application/pdf", "pdf")));
        assert_eq!(sniff_bytes(b"\xef\xbb\xbf  <svg xmlns=\"x\">"), Some(("image/svg+xml", "svg")));
        assert_eq!(sniff_bytes(b"<?xml version=\"1.0\"?>\n<svg>"), Some(("image/svg+xml", "svg")));
        assert_eq!(sniff_bytes(b"hola, solo texto"), None);
    }
}
