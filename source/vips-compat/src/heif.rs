//! libheif 1.23.5 `heif_decode_image(handle, RGB, chroma, defaults)` for the chroma libvips
//! 8.18 heifload asks for (interleaved RGB(A) at 8 bits, RRGGBB(AA)_BE above), then heifload's
//! packing of the result. Translated from libheif's `color-conversion/yuv2rgb.cc` and
//! `nclx.cc` (LGPL-3.0, Copyright Dirk Farin and the libheif contributors) and libvips
//! `foreign/heifload.c`.
//!
//! With the default decoding options (bilinear preferred, but not exclusively) libheif's
//! cheapest pipeline always takes nearest-neighbour chroma: `Op_YCbCr420_to_RGB24` /
//! `Op_YCbCr420_to_RGB32` (8-bit 4:2:0, full range: integer maths) or `Op_YCbCr_to_RGB` /
//! `Op_YCbCr420_to_RRGGBBaa` (float maths) followed by plain interleaving copies.

/// Decoded AV1 planes of one image, alpha already attached as libheif does.
pub struct Yuv<'a> {
    pub w: usize,
    pub h: usize,
    pub bits: u32,
    /// Chroma subsampling shifts (1, 1) for 4:2:0, (1, 0) 4:2:2, (0, 0) 4:4:4; `None` when the
    /// image is monochrome (`cb` and `cr` unused).
    pub sub: Option<(u32, u32)>,
    pub y: &'a [u16],
    pub cb: &'a [u16],
    pub cr: &'a [u16],
    /// The alpha item's luma plane at `bits` depth, full image size.
    pub alpha: Option<&'a [u16]>,
    /// `nclx` matrix coefficients and full-range flag.
    pub matrix: u16,
    pub full: bool,
}

/// libheif `YCbCr_to_RGB_coefficients` (r_cr, g_cb, g_cr, b_cb) for a matrix.
// shortcut: matrices 12 and 13 derive Kr/Kb from the colour primaries; they use the BT.601
// defaults here. Port `get_colour_primaries` if such files turn up.
fn coefficients(matrix: u16) -> [f32; 4] {
    let (kr, kb) = match matrix {
        1 => (0.2126f32, 0.0722f32),
        4 => (0.30, 0.11),
        5 | 6 => (0.299, 0.114),
        7 => (0.212, 0.087),
        9 | 10 => (0.2627, 0.0593),
        _ => (0.0, 0.0),
    };
    if kb != 0.0 || kr != 0.0 {
        [
            2.0 * (-kr + 1.0),
            2.0 * kb * (-kb + 1.0) / (kb + kr - 1.0),
            2.0 * kr * (-kr + 1.0) / (kb + kr - 1.0),
            2.0 * (-kb + 1.0),
        ]
    } else {
        [1.402, -0.344136, -0.714136, 1.772]
    }
}

/// libheif `clip_f_u16`.
fn clip_f(fx: f32, max: i32) -> u16 {
    ((fx + 0.5) as i32).clamp(0, max) as u16
}

/// RGB(A) samples at `bits` depth as libheif hands them to heifload, or `None` when libheif
/// has no conversion for the image.
pub fn to_rgb(p: &Yuv) -> Option<Vec<u16>> {
    let bands = if p.alpha.is_some() { 4 } else { 3 };
    let n = p.w * p.h;
    if p.y.len() < n || p.alpha.is_some_and(|a| a.len() < n) {
        return None;
    }
    let mut out = vec![0u16; n * bands];
    let Some((sx, sy)) = p.sub else {
        // shortcut: monochrome colour items copy luma to R, G and B (Op_mono_to_RGB24_32 for 8
        // bits); deeper or limited-range grey has not been checked against libheif.
        for (i, px) in out.chunks_exact_mut(bands).enumerate() {
            px[..3].fill(p.y[i]);
            if let Some(a) = p.alpha {
                px[3] = a[i];
            }
        }
        return Some(out);
    };
    let cw = p.w.div_ceil(1 << sx);
    let chroma = cw * p.h.div_ceil(1 << sy);
    if p.cb.len() < chroma || p.cr.len() < chroma {
        return None;
    }
    let bpp = p.bits as i32;
    let max = (1 << bpp) - 1;
    let half = 1 << (bpp - 1);
    let matrix = i32::from(p.matrix);
    let [r_cr, g_cb, g_cr, b_cb] = coefficients(p.matrix);
    if p.bits == 8 && (sx, sy) == (1, 1) && p.full && ![0, 8, 11, 14].contains(&matrix) {
        // Op_YCbCr420_to_RGB24 / Op_YCbCr420_to_RGB32: 8.8 fixed point.
        let fix = |c: f32| (256.0 * c).round() as i32;
        let (r_cr, g_cb, g_cr, b_cb) = (fix(r_cr), fix(g_cb), fix(g_cr), fix(b_cb));
        for y in 0..p.h {
            for x in 0..p.w {
                let c = (y / 2) * cw + x / 2;
                let (cb, cr) = (i32::from(p.cb[c]) - 128, i32::from(p.cr[c]) - 128);
                let yv = i32::from(p.y[y * p.w + x]);
                let px = &mut out[(y * p.w + x) * bands..][..bands];
                px[0] = (yv + ((r_cr * cr + 128) >> 8)).clamp(0, 255) as u16;
                px[1] = (yv + ((g_cb * cb + g_cr * cr + 128) >> 8)).clamp(0, 255) as u16;
                px[2] = (yv + ((b_cb * cb + 128) >> 8)).clamp(0, 255) as u16;
                if let Some(a) = p.alpha {
                    px[3] = a[y * p.w + x];
                }
            }
        }
        return Some(out);
    }
    if [11, 14, 17].contains(&matrix) || (matrix == 16 && bpp > 14) {
        return None;
    }
    // Op_YCbCr_to_RGB (and Op_YCbCr420_to_RRGGBBaa, the same float maths), nearest chroma.
    let offset = (16 << (bpp - 8)) as f32;
    for y in 0..p.h {
        for x in 0..p.w {
            let c = (y >> sy) * cw + (x >> sx);
            let (yy, cbv, crv) = (
                i32::from(p.y[y * p.w + x]),
                i32::from(p.cb[c]),
                i32::from(p.cr[c]),
            );
            let px = &mut out[(y * p.w + x) * bands..][..bands];
            match matrix {
                0 if p.full => [px[0], px[1], px[2]] = [crv as u16, yy as u16, cbv as u16],
                0 => {
                    px[0] = clip_f((crv as f32 - offset) * 1.1429, max);
                    px[1] = clip_f((yy as f32 - offset) * 1.1689, max);
                    px[2] = clip_f((cbv as f32 - offset) * 1.1429, max);
                }
                8 => {
                    let (cb, cr) = (cbv - half, crv - half);
                    px[0] = (yy - cb + cr).clamp(0, max) as u16;
                    px[1] = (yy + cb).clamp(0, max) as u16;
                    px[2] = (yy - cb - cr).clamp(0, max) as u16;
                }
                16 => {
                    let (yy, cb, cr) = (yy as i16, (cbv - half) as i16, (crv - half) as i16);
                    let t = yy.wrapping_sub(cb >> 1);
                    let g = t.wrapping_add(cb);
                    let b = t.wrapping_sub(cr >> 1);
                    let r = b.wrapping_add(cr);
                    let clip = |v: i16| (i32::from(v) * 4).clamp(0, max) as u16;
                    [px[0], px[1], px[2]] = [clip(r), clip(g), clip(b)];
                }
                _ => {
                    let (mut yv, mut cb, mut cr) =
                        (yy as f32, (cbv - half) as f32, (crv - half) as f32);
                    if !p.full {
                        yv = (yv - offset) * 1.1689;
                        cb *= 1.1429;
                        cr *= 1.1429;
                    }
                    px[0] = clip_f(yv + r_cr * cr, max);
                    px[1] = clip_f(yv + g_cb * cb + g_cr * cr, max);
                    px[2] = clip_f(yv + b_cb * cb, max);
                }
            }
            if let Some(a) = p.alpha {
                px[3] = a[y * p.w + x];
            }
        }
    }
    Some(out)
}

/// libvips heifload's view of [`to_rgb`]: 8-bit samples as they are, deeper ones shifted up to
/// fill 16 bits (`<< (16 - bits)`).
pub fn heifload(p: &Yuv) -> Option<Vec<u16>> {
    let mut out = to_rgb(p)?;
    if p.bits > 8 {
        let shift = 16 - p.bits;
        for v in &mut out {
            *v <<= shift;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_libheif_integer_and_float_paths() {
        // 2x2 4:2:0, BT.601 full range: Op_YCbCr420_to_RGB24 (r_cr 359, g_cb -88, g_cr -183,
        // b_cb 454).
        let (y, cb, cr) = ([100u16, 110, 120, 130], [90u16], [200u16]);
        let mut p = Yuv {
            w: 2,
            h: 2,
            bits: 8,
            sub: Some((1, 1)),
            y: &y,
            cb: &cb,
            cr: &cr,
            alpha: None,
            matrix: 6,
            full: true,
        };
        // cr 72: r += (359*72+128)>>8 = 101; cb -38: g += (-88*-38 - 183*72 + 128)>>8 = -38,
        // b += (454*-38+128)>>8 = -67.
        assert_eq!(&to_rgb(&p).unwrap()[..3], &[201, 62, 33]);
        // 4:4:4 takes the float path: 100 + 1.402 * 72 = 200.944 -> 201.
        p.sub = Some((0, 0));
        let (cb4, cr4) = ([90u16; 4], [200u16; 4]);
        p.cb = &cb4;
        p.cr = &cr4;
        assert_eq!(to_rgb(&p).unwrap()[0], 201);
        // 10 bits: heifload shifts up by 6.
        let (y10, c10) = ([512u16; 4], [512u16; 4]);
        p.bits = 10;
        p.y = &y10;
        p.cb = &c10;
        p.cr = &c10;
        assert_eq!(heifload(&p).unwrap()[0], 512 << 6);
    }
}
