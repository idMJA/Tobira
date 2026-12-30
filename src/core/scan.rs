//! Decoding Riot QR codes from camera Y-plane frames and desktop image files.

use std::path::Path;

/// Largest image accepted for desktop QR import.
pub const MAX_QR_IMAGE_BYTES: usize = 16 * 1024 * 1024;
/// Longest side the image is scaled down to before QR detection.
pub const MAX_QR_IMAGE_SIDE: u32 = 2048;
/// Largest source image accepted before scaling.
const MAX_QR_SOURCE_SIDE: u32 = 8192;
const MAX_QR_SOURCE_PIXELS: u64 = 67_108_864;

/// Rotates a camera Y plane (greyscale, possibly padded) to upright greyscale.
///
/// `rotation` is the clockwise angle in degrees needed to make the image upright.
pub fn upright_greyscale(
    bytes: &[u8],
    width: usize,
    height: usize,
    row_stride: usize,
    pixel_stride: usize,
    rotation: i32,
) -> Option<(Vec<u8>, usize, usize)> {
    if width == 0 || height == 0 || row_stride == 0 || pixel_stride == 0 {
        return None;
    }
    let rotation = rotation.rem_euclid(360);
    if !matches!(rotation, 0 | 90 | 180 | 270) {
        return None;
    }
    let (out_w, out_h) = if rotation == 90 || rotation == 270 {
        (height, width)
    } else {
        (width, height)
    };
    let len = out_w.checked_mul(out_h)?;
    if len > 32 * 1024 * 1024 {
        return None;
    }
    let max_x = width.checked_sub(1)?;
    let max_y = height.checked_sub(1)?;
    let mut out = Vec::with_capacity(len);
    for y in 0..out_h {
        for x in 0..out_w {
            let (sx, sy) = match rotation {
                0 => (x, y),
                90 => (y, max_y.checked_sub(x)?),
                180 => (max_x.checked_sub(x)?, max_y.checked_sub(y)?),
                _ => (max_x.checked_sub(y)?, x),
            };
            let row = sy.checked_mul(row_stride)?;
            let col = sx.checked_mul(pixel_stride)?;
            let idx = row.checked_add(col)?;
            out.push(*bytes.get(idx)?);
        }
    }
    Some((out, out_w, out_h))
}

fn decode_grey(grey: &[u8], width: usize, height: usize) -> Option<String> {
    let mut prepared =
        rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| grey[y * width + x]);
    for grid in prepared.detect_grids() {
        if let Ok((_, text)) = grid.decode() {
            return Some(text);
        }
    }
    None
}

/// Decodes the first readable QR payload from a camera Y plane, if any.
pub fn decode_qr_y(
    bytes: &[u8],
    width: usize,
    height: usize,
    row_stride: usize,
    pixel_stride: usize,
    rotation: i32,
) -> Option<String> {
    let (grey, w, h) = upright_greyscale(bytes, width, height, row_stride, pixel_stride, rotation)?;
    decode_grey(&grey, w, h)
}

/// Decodes the first readable QR payload from an RGBA8 raster, compositing transparency onto white.
pub fn decode_qr_rgba(rgba: &[u8], width: u32, height: u32) -> Option<String> {
    if width == 0 || height == 0 {
        return None;
    }
    let w = usize::try_from(width).ok()?;
    let h = usize::try_from(height).ok()?;
    let pixels = w.checked_mul(h)?;
    if pixels == 0 || pixels > MAX_QR_SOURCE_PIXELS as usize || rgba.len() != pixels.checked_mul(4)? {
        return None;
    }
    let mut grey = Vec::with_capacity(pixels);
    for px in rgba.chunks_exact(4) {
        let a = u32::from(px[3]);
        let inv = 255 - a;
        let r = (u32::from(px[0]) * a + 255 * inv + 127) / 255;
        let g = (u32::from(px[1]) * a + 255 * inv + 127) / 255;
        let b = (u32::from(px[2]) * a + 255 * inv + 127) / 255;
        grey.push(((2126 * r + 7152 * g + 722 * b + 5000) / 10000) as u8);
    }
    if let Some(text) = decode_grey(&grey, w, h) {
        return Some(text);
    }
    for value in &mut grey {
        *value = 255 - *value;
    }
    decode_grey(&grey, w, h)
}

/// Decodes a QR payload from an encoded raster image (PNG, JPEG, WebP, GIF, BMP, ...).
///
/// Returns `Err(())` when the image can't be read or decoded, and `Ok(None)` when the image has
/// no readable QR code.
pub fn decode_qr_image_bytes(bytes: &[u8]) -> Result<Option<String>, ()> {
    if bytes.is_empty() || bytes.len() > MAX_QR_IMAGE_BYTES {
        return Err(());
    }
    let limits = rune::image::ImageLimits::new()
        .with_max_side(MAX_QR_IMAGE_SIDE)
        .with_max_pixels(u64::from(MAX_QR_IMAGE_SIDE) * u64::from(MAX_QR_IMAGE_SIDE))
        .with_max_source_side(MAX_QR_SOURCE_SIDE)
        .with_max_source_pixels(MAX_QR_SOURCE_PIXELS)
        .with_max_encoded_bytes(MAX_QR_IMAGE_BYTES as u64);
    let decoded = rune::task::block_on(rune::image::decode_rgba_scaled(
        bytes.to_vec(),
        MAX_QR_IMAGE_SIDE,
        limits,
    ))
    .map_err(|_| ())?;
    let (width, height, rgba) = decoded;
    Ok(decode_qr_rgba(&rgba, width, height))
}

/// Reads a bounded image file and decodes its QR payload.
pub fn decode_qr_image_file(path: &Path) -> Result<Option<String>, ()> {
    let meta = std::fs::metadata(path).map_err(|_| ())?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_QR_IMAGE_BYTES as u64 {
        return Err(());
    }
    let bytes = std::fs::read(path).map_err(|_| ())?;
    decode_qr_image_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const QR_PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUgAAAGQAAABkAQMAAABKLAcXAAAABlBMVEUAAAD///+l2Z/dAAAAAnRSTlP//8i138cAAAAJcEhZcwAACxIAAAsSAdLdfvwAAACQSURBVDiNvdPBCQQxDENRdfD771IdaLEHlhyjgV1fzMshsY2jnKE/SBIWkyqRYG/qJHA21ZLeiTlplRA4esiVpLnmnBlXmrDY3EixZrgqBYOZUycF2U7cCTwv2+oUwBiZTknknXAlSWwNTw/XYt73VtFJ0y8mL8Te80IRzy++V6be7D9utFs+e/Cd2Z3O+L0+m6LyVxtZqQkAAAAASUVORK5CYII=";

    fn qr_png() -> Vec<u8> {
        use base64::Engine;
        base64::engine::general_purpose::STANDARD
            .decode(QR_PNG_BASE64)
            .unwrap()
    }

    #[test]
    fn rotates_y_plane_clockwise() {
        // 2x3 source: rows [1 2] [3 4] [5 6]
        let src = [1u8, 2, 3, 4, 5, 6];
        let (rot90, w, h) = upright_greyscale(&src, 2, 3, 2, 1, 90).unwrap();
        assert_eq!((w, h), (3, 2));
        // 90° clockwise: rows [5 3 1] [6 4 2]
        assert_eq!(rot90, vec![5, 3, 1, 6, 4, 2]);
        let (rot180, w, h) = upright_greyscale(&src, 2, 3, 2, 1, 180).unwrap();
        assert_eq!((w, h), (2, 3));
        assert_eq!(rot180, vec![6, 5, 4, 3, 2, 1]);
        let (rot270, w, h) = upright_greyscale(&src, 2, 3, 2, 1, 270).unwrap();
        assert_eq!((w, h), (3, 2));
        assert_eq!(rot270, vec![2, 4, 6, 1, 3, 5]);
    }

    #[test]
    fn honours_row_and_pixel_stride() {
        // 2x2 with row stride 4 and pixel stride 2: row0 at 0..4 (x at 0,2), row1 at 4..8 (x at 4,6)
        let src = [10u8, 0, 20, 0, 30, 0, 40, 0];
        let (grey, w, h) = upright_greyscale(&src, 2, 2, 4, 2, 0).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(grey, vec![10, 20, 30, 40]);
    }

    #[test]
    fn rejects_invalid_frames() {
        assert!(decode_qr_y(&[], 0, 0, 0, 1, 0).is_none());
        assert!(decode_qr_y(&[1, 2, 3], 2, 2, 2, 1, 0).is_none());
        assert!(decode_qr_y(&[1, 2, 3, 4], 2, 2, 2, 1, 45).is_none());
        assert!(decode_qr_y(&[0; 64], 8, 8, 8, 1, 0).is_none());
    }

    #[test]
    fn decodes_qr_from_png_bytes_and_rgba() {
        let png = qr_png();
        assert_eq!(
            decode_qr_image_bytes(&png).unwrap().as_deref(),
            Some("abc-1:eu")
        );
        let limits = rune::image::ImageLimits::new();
        let (w, h, mut rgba) =
            rune::task::block_on(rune::image::decode_rgba_scaled(png, 1024, limits)).unwrap();
        assert_eq!(decode_qr_rgba(&rgba, w, h).as_deref(), Some("abc-1:eu"));
        // Transparent light background still decodes when composited on white.
        for px in rgba.chunks_exact_mut(4) {
            if px[0] >= 128 {
                px[3] = 0;
            }
        }
        assert_eq!(decode_qr_rgba(&rgba, w, h).as_deref(), Some("abc-1:eu"));
    }

    #[test]
    fn rejects_invalid_images_and_blank_rasters() {
        assert!(decode_qr_image_bytes(&[]).is_err());
        assert!(decode_qr_image_bytes(b"not an image").is_err());
        assert!(decode_qr_image_bytes(&vec![0; MAX_QR_IMAGE_BYTES + 1]).is_err());
        let blank = vec![255u8; 64 * 64 * 4];
        assert_eq!(decode_qr_rgba(&blank, 64, 64), None);
        assert_eq!(decode_qr_rgba(&[0; 12], 1, 2), None);
    }

    #[test]
    fn decodes_qr_from_file_with_size_bounds() {
        let dir = std::env::temp_dir().join(format!(
            "tobira-qr-scan-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("qr.png");
        std::fs::write(&good, qr_png()).unwrap();
        assert_eq!(
            decode_qr_image_file(&good).unwrap().as_deref(),
            Some("abc-1:eu")
        );
        let bad = dir.join("bad.png");
        std::fs::write(&bad, b"not an image").unwrap();
        assert!(decode_qr_image_file(&bad).is_err());
        assert!(decode_qr_image_file(&dir).is_err());
        assert!(decode_qr_image_file(&dir.join("missing.png")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
