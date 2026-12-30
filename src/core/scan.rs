//! Decoding Riot QR codes from camera Y-plane frames.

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
    let mut prepared = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| grey[y * w + x]);
    for grid in prepared.detect_grids() {
        if let Ok((_, text)) = grid.decode() {
            return Some(text);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
