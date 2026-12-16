//! libvips 8.18 arithmetic that Framewell reproduces bit for bit: `vips_resize` (box `shrink`
//! then Lanczos3 `reduce`, Catmull-Rom `affine` to enlarge) and `vips_rotate` (bilinear
//! `vips_affine` on premultiplied float pixels).
//!
//! This crate is licensed LGPL-3.0-or-later (see LICENSE and COPYING.GPL3): it
//! translates libvips code (LGPL-2.1-or-later, used under LGPL-3.0) and libheif code
//! (LGPL-3.0). It builds as a separate DLL so Framewell loads it dynamically and anyone can
//! replace it with a modified build that keeps the C interface below.
//!
//! GIF output (`fwv_gifsave`) is libvips `cgifsave` (`gifsave.rs`) over translations of
//! cgif 0.5.4 (`cgif.rs`, MIT) and libimagequant 2.4.1 (`liq.rs`, BSD-2-Clause). AVIF colour
//! (`fwv_heif_rgb`) is libheif 1.23.5's YCbCr -> RGB as libvips heifload asks for it
//! (`heif.rs`).

use image::RgbaImage;

mod cgif;
mod gifsave;
pub mod heif;
pub mod liq;

/// A sample type `vips_resize` handles: uchar or ushort.
pub trait Sample: Copy + Default + Into<i32> {
    const MAX: i32;
    /// The value of an in-range `i32`.
    fn from_i32(v: i32) -> Self;
    /// `vips_shrinkh` / `vips_shrinkv`: the box average of `n` samples whose `sum` starts at
    /// `n / 2`.
    fn average(sum: u32, n: usize) -> Self;
}

impl Sample for u8 {
    const MAX: i32 = 255;
    fn from_i32(v: i32) -> Self {
        v as u8
    }
    fn average(sum: u32, n: usize) -> Self {
        // The uchar path divides by multiplying with a 32-bit reciprocal.
        let multiplier = ((1u64 << 32) / (256 * n as u64)) as u32;
        (sum.wrapping_mul(multiplier) >> 24) as u8
    }
}

impl Sample for u16 {
    const MAX: i32 = 65535;
    fn from_i32(v: i32) -> Self {
        v as u16
    }
    fn average(sum: u32, n: usize) -> Self {
        (sum / n as u32) as u16
    }
}

/// Interleaved pixels, 8-bit unless said otherwise.
#[derive(Clone)]
pub struct Plane<T = u8> {
    pub w: usize,
    pub h: usize,
    pub bands: usize,
    pub data: Vec<T>,
}

impl<T: Sample> Plane<T> {
    fn at(&self, x: usize, y: usize, b: usize) -> T {
        self.data[(y * self.w + x) * self.bands + b]
    }
}

const TRANSFORM_SCALE: i64 = 64;
const INTERPOLATE_SHIFT: i32 = 12;
const INTERPOLATE_SCALE: f64 = 4096.0;

/// libvips `VIPS_ROUND_UINT`.
fn round_uint(r: f64) -> usize {
    (r + 0.5) as usize
}

/// libvips `VIPS_ROUND_INT`.
fn round_int(r: f64) -> i64 {
    if r > 0.0 {
        (r + 0.5) as i64
    } else {
        (r - 0.5) as i64
    }
}

fn lanczos3(x: f64) -> f64 {
    let sinc = |x: f64| {
        if x == 0.0 {
            1.0
        } else {
            let x = x * std::f64::consts::PI;
            x.sin() / x
        }
    };
    if (-3.0..=3.0).contains(&x) {
        sinc(x) * sinc(x / 3.0)
    } else {
        0.0
    }
}

/// `vips_reduce_make_mask` for Lanczos3, as the 4096-scaled shorts the uchar path uses.
fn masks(n: usize, shrink: f64) -> Vec<Vec<i32>> {
    (0..=TRANSFORM_SCALE)
        .map(|t| {
            let x = f64::from(t as f32 / TRANSFORM_SCALE as f32);
            let half = x + n as f64 / 2.0 - 1.0;
            let c: Vec<f64> = (0..n)
                .map(|i| lanczos3((i as f64 - half) / shrink))
                .collect();
            let sum: f64 = c.iter().sum();
            c.iter()
                .map(|v| ((v / sum) * INTERPOLATE_SCALE) as i16 as i32)
                .collect()
        })
        .collect()
}

/// The table index libvips derives from a coordinate (round to nearest 1/64).
fn table_index(pos: f64) -> usize {
    let s = (pos * (TRANSFORM_SCALE * 2) as f64) as i64;
    (((s & (TRANSFORM_SCALE * 2 - 1)) + 1) >> 1) as usize
}

fn fixed<T: Sample>(sum: i32) -> T {
    T::from_i32(((sum + (1 << (INTERPOLATE_SHIFT - 1))) >> INTERPOLATE_SHIFT).clamp(0, T::MAX))
}

/// `vips_shrinkh` / `vips_shrinkv` with `ceil`: box average, edge pixels repeated.
fn shrink<T: Sample>(p: &Plane<T>, n: usize, horizontal: bool) -> Plane<T> {
    let (w, h) = if horizontal {
        (p.w.div_ceil(n), p.h)
    } else {
        (p.w, p.h.div_ceil(n))
    };
    let mut data = Vec::with_capacity(w * h * p.bands);
    for y in 0..h {
        for x in 0..w {
            for b in 0..p.bands {
                let mut sum = (n / 2) as u32;
                for k in 0..n {
                    let v: i32 = if horizontal {
                        p.at((x * n + k).min(p.w - 1), y, b)
                    } else {
                        p.at(x, (y * n + k).min(p.h - 1), b)
                    }
                    .into();
                    sum += v as u32;
                }
                data.push(T::average(sum, n));
            }
        }
    }
    Plane {
        w,
        h,
        bands: p.bands,
        data,
    }
}

/// `vips_reduceh` / `vips_reducev` with Lanczos3 and `gap`.
fn reduce<T: Sample>(p: &Plane<T>, factor: f64, gap: f64, horizontal: bool) -> Plane<T> {
    let size_in = if horizontal { p.w } else { p.h };
    let size = round_uint(size_in as f64 / factor);
    let mut extra = size as f64 * factor - size_in as f64;
    let mut residual = factor;
    let mut src = p.clone();
    let int_shrink = 1f64.max((size_in as f64 / size as f64 / gap).floor()) as usize;
    if int_shrink > 1 {
        src = shrink(p, int_shrink, horizontal);
        residual /= int_shrink as f64;
        extra /= int_shrink as f64;
    }
    if residual == 1.0 {
        return src;
    }
    let n = 2 * (3.0 * residual).round_ties_even() as usize + 1;
    let offset = (1.0 + extra) / 2.0 - 1.0;
    let masks = masks(n, residual);
    let pad = n.div_ceil(2) as i64 - 1;
    let (w, h) = if horizontal {
        (size, src.h)
    } else {
        (src.w, size)
    };
    let mut data = vec![T::default(); w * h * p.bands];
    let limit = (if horizontal { src.w } else { src.h }) as i64 - 1;
    // The output coordinate advances by `residual` from its region start, as libvips accumulates it.
    let mut pos = 0.5 * residual - 0.5 - offset;
    for o in 0..size {
        // `vips_reducev_uchar_vector_gen` restarts Y at each output region, and the
        // `vips_sequential(tile_height: 10)` line cache after reducev asks for 10-line regions.
        if !horizontal && o % 10 == 0 {
            pos = (o as f64 + 0.5) * residual - 0.5 - offset;
        }
        let start = pos as i64;
        let mask = &masks[table_index(pos)];
        let taps: Vec<usize> = (0..n as i64)
            .map(|i| (start + i - pad).clamp(0, limit) as usize)
            .collect();
        for a in 0..(if horizontal { h } else { w }) {
            for b in 0..p.bands {
                let mut sum = 0i32;
                for (c, &t) in mask.iter().zip(&taps) {
                    let v = if horizontal {
                        src.at(t, a, b)
                    } else {
                        src.at(a, t, b)
                    };
                    sum += c * v.into();
                }
                let (x, y) = if horizontal { (o, a) } else { (a, o) };
                data[(y * w + x) * p.bands + b] = fixed(sum);
            }
        }
        pos += residual;
    }
    Plane {
        w,
        h,
        bands: p.bands,
        data,
    }
}

/// Catmull-Rom coefficients as `vips_interpolate_bicubic` tabulates them.
fn catmull_table() -> Vec<[i32; 4]> {
    (0..=TRANSFORM_SCALE)
        .map(|t| {
            let x = f64::from(t as f32 / TRANSFORM_SCALE as f32);
            let cr1 = 1. - x;
            let cr2 = -0.5 * x;
            let cr3 = cr1 * cr2;
            let cone = cr1 * cr3;
            let cfou = x * cr3;
            let cr4 = cfou - cone;
            let ctwo = cr1 - cone + cr4;
            let cthr = x - cfou - cr4;
            [cone, ctwo, cthr, cfou].map(|c| (c * INTERPOLATE_SCALE) as i32)
        })
        .collect()
}

/// The enlarging `vips_affine` of `vips_resize`: bicubic, `idx = idy = 0.5`, edges copied.
///
/// A scale-only affine is generated in full-width strips (`VIPS_DEMAND_STYLE_FATSTRIP`) and
/// `vips_affine_gen` steps `ix += ddx` along each row, so the sample positions (and the 1/64
/// table index they round to) carry that accumulated rounding; it is kept here. shortcut: when
/// Sharp then crops (`fit: cover`), its rows start at the crop's left edge instead of 0, which
/// can move a tie by one table step; pass the crop offset through the C interface if a case
/// ever shows it.
fn enlarge<T: Sample>(p: &Plane<T>, hs: f64, vs: f64) -> Plane<T> {
    let (w, h) = (
        round_int(p.w as f64 * hs) as usize,
        round_int(p.h as f64 * vs) as usize,
    );
    // `vips__transform_calc_inverse` of [hs, 0, 0, vs].
    let det = hs * vs - 0.0 * 0.0;
    let (ia, ib, ic, id) = (vs / det, -0.0 / det, -0.0 / det, hs / det);
    let table = catmull_table();
    let mut data = vec![T::default(); w * h * p.bands];
    let (pw, ph) = (p.w as i64, p.h as i64);
    for y in 0..h {
        let (ox, oy) = (0.0, y as f64);
        // Bordered-image coordinates: the input sits 2 pixels in (idx = 0.5 - 1, window
        // offset 1).
        let mut ix = ia * ox + ib * oy;
        let mut iy = ic * ox + id * oy;
        ix -= -0.5;
        iy -= -0.5;
        ix += 1.0;
        iy += 1.0;
        for x in 0..w {
            let (fx, fy) = (ix.floor() as i64, iy.floor() as i64);
            if !(fx < 1 || fx > pw + 1 || fy < 1 || fy > ph + 1) {
                let (cx, cy) = (&table[table_index(ix)], &table[table_index(iy)]);
                let (x0, y0) = (ix as i64 - 1, iy as i64 - 1);
                for b in 0..p.bands {
                    let px = |dx: i64, dy: i64| {
                        let sx = (x0 + dx - 2).clamp(0, pw - 1) as usize;
                        let sy = (y0 + dy - 2).clamp(0, ph - 1) as usize;
                        p.at(sx, sy, b).into()
                    };
                    let round = |v: i32| (v + (1 << (INTERPOLATE_SHIFT - 1))) >> INTERPOLATE_SHIFT;
                    let rows = [0, 1, 2, 3]
                        .map(|dy| round((0..4).map(|dx| cx[dx] * px(dx as i64, dy)).sum()));
                    let v = round((0..4).map(|j| cy[j] * rows[j]).sum());
                    data[(y * w + x) * p.bands + b] = T::from_i32(v.clamp(0, T::MAX));
                }
            }
            // background (outside): transparent black
            ix += ia;
            iy += ic;
        }
    }
    Plane {
        w,
        h,
        bands: p.bands,
        data,
    }
}

/// `vips_resize(in, hscale, vscale)` with the Lanczos3 kernel and the default gap of 2.
pub fn vips_resize<T: Sample>(p: &Plane<T>, hscale: f64, vscale: f64) -> Plane<T> {
    let hscale = hscale.max(1.0 / p.w as f64);
    let vscale = vscale.max(1.0 / p.h as f64);
    let mut out = p.clone();
    if vscale < 1.0 {
        out = reduce(&out, 1.0 / vscale, 2.0, false);
    }
    if hscale < 1.0 {
        out = reduce(&out, 1.0 / hscale, 2.0, true);
    }
    if hscale > 1.0 || vscale > 1.0 {
        out = enlarge(&out, hscale.max(1.0), vscale.max(1.0));
    }
    out
}

/// Sharp's resize of a 16-bit (RGB16) image: with alpha, `vips_premultiply` (max_alpha 65535)
/// and the truncating cast back to ushort, `vips_resize`, then `vips_unpremultiply` and the
/// cast again. Sharp skips all of it when both scales are 1.
pub fn sharp_resize16(p: &Plane<u16>, hscale: f64, vscale: f64) -> Plane<u16> {
    if hscale == 1.0 && vscale == 1.0 {
        return p.clone();
    }
    let alpha = p.bands == 4;
    let mut q = p.clone();
    if alpha {
        for px in q.data.as_chunks_mut::<4>().0 {
            let nalpha = (f64::from(px[3]) / 65535.0) as f32;
            for v in &mut px[..3] {
                *v = (f32::from(*v) * nalpha) as u16;
            }
        }
    }
    let mut out = vips_resize(&q, hscale, vscale);
    if alpha {
        for px in out.data.as_chunks_mut::<4>().0 {
            let factor = if px[3] == 0 {
                0.0
            } else {
                (65535.0 / f64::from(px[3])) as f32
            };
            for v in &mut px[..3] {
                *v = (factor * f32::from(*v)).clamp(0.0, 65535.0) as u16;
            }
        }
    }
    out
}

/// libvips `VIPS_ROUND_INT`.
fn round_int_rotate(r: f64) -> i64 {
    if r > 0.0 {
        (r + 0.5) as i64
    } else {
        (r - 0.5) as i64
    }
}

/// `vips_rotate(angle)` with a transparent background, as Sharp calls it: `vips_affine` with
/// the bounding-box output area, bilinear sampling on premultiplied float pixels and a
/// truncating cast back to 8 bits.
pub fn rotate(image: &RgbaImage, angle: f64) -> RgbaImage {
    let (w, h) = (image.width() as i64, image.height() as i64);
    let rad = (angle / 360.0) * 2.0 * std::f64::consts::PI;
    let (a, b) = (rad.cos(), -rad.sin());
    let (c, d) = (-b, a);
    let inv = 1.0 / (a * d - b * c);
    let (ia, ib, ic, id) = (inv * d, -inv * b, -inv * c, inv * a);
    let corners = [
        (0.0, 0.0),
        (0.0, h as f64),
        (w as f64, 0.0),
        (w as f64, h as f64),
    ];
    let fwd = corners.map(|(x, y)| (a * x + b * y, c * x + d * y));
    let fold = |f: fn(f64, f64) -> f64, i: usize| {
        fwd.iter()
            .map(|p| if i == 0 { p.0 } else { p.1 })
            .reduce(f)
            .unwrap_or(0.0)
    };
    let (left, right) = (fold(f64::min, 0), fold(f64::max, 0));
    let (top, bottom) = (fold(f64::min, 1), fold(f64::max, 1));
    let (oleft, otop) = (round_int_rotate(left), round_int_rotate(top));
    let (ow, oh) = (
        round_int_rotate(right - left).max(1),
        round_int_rotate(bottom - top).max(1),
    );

    // Premultiplied float copy with a one pixel transparent border (libvips embeds one).
    let (ew, eh) = (w + 3, h + 3);
    let mut pre = vec![0f32; (ew * eh * 4) as usize];
    for (x, y, p) in image.enumerate_pixels() {
        let nalpha = (f64::from(p.0[3]) / 255.0) as f32;
        let i = (((i64::from(y) + 1) * ew + i64::from(x) + 1) * 4) as usize;
        for k in 0..3 {
            pre[i + k] = f32::from(p.0[k]) * nalpha;
        }
        pre[i + 3] = f32::from(p.0[3]);
    }
    let mut out = RgbaImage::new(ow as u32, oh as u32);
    for (x, y, q) in out.enumerate_pixels_mut() {
        let ox = (i64::from(x) + oleft) as f64;
        let oy = (i64::from(y) + otop) as f64;
        // Input coordinates in the bordered image (libvips: idx = -1 after the embed).
        let ix = ia * ox + ib * oy + 1.0;
        let iy = ic * ox + id * oy + 1.0;
        let (fx, fy) = (ix.floor() as i64, iy.floor() as i64);
        if fx < 0 || fx > w || fy < 0 || fy > h {
            continue;
        }
        let (x0, y0) = (ix as i64, iy as i64);
        let (dx, dy) = (ix - x0 as f64, iy - y0 as f64);
        let yd = 1.0 - dy;
        let c4 = dy * dx;
        let c2 = yd * dx;
        let c3 = dy - c4;
        let c1 = yd - c2;
        let at = |px: i64, py: i64, k: usize| f64::from(pre[((py * ew + px) * 4) as usize + k]);
        let mut v = [0f32; 4];
        for (k, slot) in v.iter_mut().enumerate() {
            *slot = (c1 * at(x0, y0, k)
                + c2 * at(x0 + 1, y0, k)
                + c3 * at(x0, y0 + 1, k)
                + c4 * at(x0 + 1, y0 + 1, k)) as f32;
        }
        // vips_unpremultiply (float) then vips_cast to uchar, which truncates.
        let alpha = v[3];
        let factor = if alpha.abs() < 0.01 {
            0.0
        } else {
            (255.0 / f64::from(alpha)) as f32
        };
        let cast = |f: f32| f64::from(f).clamp(0.0, 255.0) as u8;
        for k in 0..3 {
            q.0[k] = cast(factor * v[k]);
        }
        q.0[3] = cast(alpha.clamp(0.0, 255.0));
    }
    out
}

/// An image the DLL allocated; give it back with [`fwv_free`].
#[repr(C)]
pub struct FwvImage {
    pub data: *mut u8,
    pub len: usize,
    pub width: usize,
    pub height: usize,
    pub bands: usize,
}

impl FwvImage {
    fn from_vec(data: Vec<u8>, width: usize, height: usize, bands: usize) -> Self {
        let mut data = data.into_boxed_slice();
        let len = data.len();
        let ptr = data.as_mut_ptr();
        std::mem::forget(data);
        Self {
            data: ptr,
            len,
            width,
            height,
            bands,
        }
    }
    fn empty() -> Self {
        Self {
            data: std::ptr::null_mut(),
            len: 0,
            width: 0,
            height: 0,
            bands: 0,
        }
    }
}

/// Version of the C interface; the loader refuses a DLL with another one.
#[unsafe(no_mangle)]
pub extern "C" fn fwv_abi_version() -> u32 {
    4
}

/// `u16` samples as native-endian bytes, the layout `fwv_*16` results use.
fn u16_bytes(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|s| s.to_ne_bytes()).collect()
}

/// [`sharp_resize16`] of `width * height * bands` ushort samples at `src`. The result holds
/// native-endian ushort samples (`len` counts bytes); empty on bad input.
///
/// # Safety
/// `src` must point to `width * height * bands` readable `u16`s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fwv_sharp_resize16(
    src: *const u16,
    width: usize,
    height: usize,
    bands: usize,
    hscale: f64,
    vscale: f64,
) -> FwvImage {
    let Some(len) = width.checked_mul(height).and_then(|n| n.checked_mul(bands)) else {
        return FwvImage::empty();
    };
    if src.is_null() || len == 0 || !(1..=4).contains(&bands) {
        return FwvImage::empty();
    }
    // SAFETY: the caller guarantees `len` readable samples at `src`.
    let data = unsafe { std::slice::from_raw_parts(src, len) }.to_vec();
    let out = sharp_resize16(
        &Plane {
            w: width,
            h: height,
            bands,
            data,
        },
        hscale,
        vscale,
    );
    FwvImage::from_vec(u16_bytes(&out.data), out.w, out.h, out.bands)
}

/// libheif's YCbCr -> RGB(A) as libvips heifload returns it ([`heif::heifload`]). Planes are
/// `u16` samples at `bits` depth: `y` and `alpha` (null for none) `width * height`, `cb` and
/// `cr` `ceil(width / 2^sub_x) * ceil(height / 2^sub_y)`; `sub_x < 0` means monochrome. The
/// result is RGB or RGBA, one byte per sample for 8 bits, else native-endian ushort samples;
/// empty when libheif has no conversion or on bad input.
///
/// # Safety
/// Each non-null plane must hold the samples described above.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fwv_heif_rgb(
    y: *const u16,
    cb: *const u16,
    cr: *const u16,
    alpha: *const u16,
    width: usize,
    height: usize,
    bits: u32,
    sub_x: i32,
    sub_y: i32,
    matrix: u16,
    full: bool,
) -> FwvImage {
    let Some(n) = width.checked_mul(height) else {
        return FwvImage::empty();
    };
    let sub = (sub_x >= 0).then(|| (sub_x.clamp(0, 1) as u32, sub_y.clamp(0, 1) as u32));
    if y.is_null() || n == 0 || !(8..=16).contains(&bits) {
        return FwvImage::empty();
    }
    let chroma = sub.map_or(0, |(sx, sy)| {
        width.div_ceil(1 << sx) * height.div_ceil(1 << sy)
    });
    if chroma > 0 && (cb.is_null() || cr.is_null()) {
        return FwvImage::empty();
    }
    // SAFETY: the caller guarantees the plane sizes documented above.
    let planes = unsafe {
        (
            std::slice::from_raw_parts(y, n),
            if chroma > 0 {
                std::slice::from_raw_parts(cb, chroma)
            } else {
                &[]
            },
            if chroma > 0 {
                std::slice::from_raw_parts(cr, chroma)
            } else {
                &[]
            },
            (!alpha.is_null()).then(|| std::slice::from_raw_parts(alpha, n)),
        )
    };
    let yuv = heif::Yuv {
        w: width,
        h: height,
        bits,
        sub,
        y: planes.0,
        cb: planes.1,
        cr: planes.2,
        alpha: planes.3,
        matrix,
        full,
    };
    let bands = if alpha.is_null() { 3 } else { 4 };
    match heif::heifload(&yuv) {
        Some(v) if bits == 8 => {
            FwvImage::from_vec(v.iter().map(|&s| s as u8).collect(), width, height, bands)
        }
        Some(v) => FwvImage::from_vec(u16_bytes(&v), width, height, bands),
        None => FwvImage::empty(),
    }
}

/// Sharp's `gif({ delay, loop, effort })` of `n_frames` RGBA frames of `width * height`
/// pixels, one delay (ms) per frame, libvips `loop` (0 forever, 1 once). Returns the GIF bytes
/// as a `len x 1` single-band image, or an empty image on bad input.
///
/// # Safety
/// `frames` must point to `n_frames * width * height * 4` readable bytes and `delays` to
/// `n_frames` readable `i32`s.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fwv_gifsave(
    frames: *const u8,
    width: usize,
    height: usize,
    n_frames: usize,
    delays: *const i32,
    loop_count: i32,
    effort: u32,
) -> FwvImage {
    let Some(len) = width
        .checked_mul(height)
        .and_then(|n| n.checked_mul(4))
        .and_then(|n| n.checked_mul(n_frames))
    else {
        return FwvImage::empty();
    };
    if frames.is_null() || delays.is_null() || len == 0 {
        return FwvImage::empty();
    }
    // SAFETY: the caller guarantees `len` readable bytes at `frames` and `n_frames` delays.
    let (data, delays) = unsafe {
        (
            std::slice::from_raw_parts(frames, len),
            std::slice::from_raw_parts(delays, n_frames),
        )
    };
    match gifsave::gifsave(data, width, height, delays, loop_count, effort) {
        Ok(bytes) => {
            let n = bytes.len();
            FwvImage::from_vec(bytes, n, 1, 1)
        }
        Err(_) => FwvImage::empty(),
    }
}

/// `vips_resize` of `width * height * bands` bytes at `src`. Returns an empty image on bad input.
///
/// # Safety
/// `src` must point to `width * height * bands` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fwv_resize(
    src: *const u8,
    width: usize,
    height: usize,
    bands: usize,
    hscale: f64,
    vscale: f64,
) -> FwvImage {
    let Some(len) = width.checked_mul(height).and_then(|n| n.checked_mul(bands)) else {
        return FwvImage::empty();
    };
    if src.is_null() || len == 0 {
        return FwvImage::empty();
    }
    // SAFETY: the caller guarantees `len` readable bytes at `src`.
    let data = unsafe { std::slice::from_raw_parts(src, len) }.to_vec();
    let out = vips_resize(
        &Plane {
            w: width,
            h: height,
            bands,
            data,
        },
        hscale,
        vscale,
    );
    FwvImage::from_vec(out.data, out.w, out.h, out.bands)
}

/// `vips_rotate(angle)` with a transparent background on RGBA bytes.
///
/// # Safety
/// `src` must point to `width * height * 4` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fwv_rotate(
    src: *const u8,
    width: u32,
    height: u32,
    angle: f64,
) -> FwvImage {
    let len = width as usize * height as usize * 4;
    if src.is_null() || len == 0 {
        return FwvImage::empty();
    }
    // SAFETY: the caller guarantees `len` readable bytes at `src`.
    let data = unsafe { std::slice::from_raw_parts(src, len) }.to_vec();
    let Some(image) = RgbaImage::from_raw(width, height, data) else {
        return FwvImage::empty();
    };
    let out = rotate(&image, angle);
    let (w, h) = (out.width() as usize, out.height() as usize);
    FwvImage::from_vec(out.into_raw(), w, h, 4)
}

/// Frees an image returned by this DLL.
///
/// # Safety
/// `image` must come from `fwv_resize` or `fwv_rotate` and be freed once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn fwv_free(image: FwvImage) {
    if !image.data.is_null() {
        // SAFETY: `data`/`len` came from a boxed slice leaked in `FwvImage::from_vec`.
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(image.data, image.len)) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c_interface_round_trips() {
        let src = vec![128u8; 40 * 30 * 4];
        // SAFETY: `src` holds 40 * 30 * 4 bytes; each image is freed once.
        unsafe {
            let out = fwv_resize(src.as_ptr(), 40, 30, 4, 0.5, 0.5);
            assert_eq!(
                (out.width, out.height, out.bands, out.len),
                (20, 15, 4, 20 * 15 * 4)
            );
            assert!(
                std::slice::from_raw_parts(out.data, out.len)
                    .iter()
                    .all(|&v| v == 128)
            );
            fwv_free(out);
            let turned = fwv_rotate(src.as_ptr(), 40, 30, 90.0);
            assert_eq!((turned.width, turned.height), (30, 40));
            fwv_free(turned);
            assert!(
                fwv_resize(std::ptr::null(), 40, 30, 4, 0.5, 0.5)
                    .data
                    .is_null()
            );
        }
        assert_eq!(fwv_abi_version(), 4);
    }
}
