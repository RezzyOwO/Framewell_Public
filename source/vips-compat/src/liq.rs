//! libimagequant 2.4.1 (the lovell/libimagequant fork Sharp 0.35.5 bundles; BSD-2-Clause,
//! © 1997-2002 Greg Roelofs, © 2009-2014 Kornel Lesiński, © 1989, 1991 Jef Poskanzer: see
//! NOTICE.md) translated to Rust, limited to what libvips 8.18 `cgifsave` asks of it: quality
//! 0-100, at most 255 colours, speed `11 - effort` (Sharp's `effort: 3` is speed 8, its default
//! 7 is speed 4: contrast and dither maps, feedback loop, Voronoi iterations), Floyd-Steinberg
//! remap, single-threaded (the build Sharp bundles has no OpenMP).
//!
//! Float arithmetic follows the C expression by expression (f32 where C uses float, f64
//! where it promotes), `colordifference` sums lanes like the SSE build (`g + (r + b)`), and
//! the C runtime's `qsort` and `rand` are reproduced as the UCRT that Sharp's DLL links.

/// libimagequant `f_pixel`: premultiplied colour in the internal gamma.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct FPixel {
    pub a: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

/// `liq_color` / `rgba_pixel`.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

const INTERNAL_GAMMA: f64 = 0.5499;
const MAX_DIFF: f64 = 1e20;
/// `liq_image_create_rgba(..., gamma 0)`.
pub const GAMMA: f64 = 0.45455;
/// cgifsave: `VIPS_MIN(255, 1 << bitdepth)`.
const MAX_COLORS: usize = 255;
/// `LIQ_HIGH_MEMORY_LIMIT`.
const HIGH_MEMORY_LIMIT: usize = 1 << 26;

/// The `liq_attr` settings `liq_set_speed` derives (quality 0-100, 255 colours).
#[derive(Clone, Copy, Debug)]
pub struct Attr {
    voronoi_iterations: u32,
    voronoi_iteration_limit: f64,
    feedback_loop_trials: i32,
    max_histogram_entries: u32,
    min_posterization_input: u32,
    fast_palette: bool,
    use_dither_map: bool,
    use_contrast_maps: bool,
}

impl Attr {
    /// `liq_set_speed(speed)`, 1-10, with `omp_get_max_threads() == 1`.
    pub fn speed(speed: u32) -> Self {
        let speed = speed.clamp(1, 10);
        let iterations = 8u32.saturating_sub(speed);
        let use_dither_map = speed <= 5;
        Attr {
            voronoi_iterations: iterations + iterations * iterations / 2,
            voronoi_iteration_limit: 1.0 / f64::from(1u32 << (23 - speed)),
            feedback_loop_trials: (56 - 9 * speed as i32).max(0),
            max_histogram_entries: (1 << 17) + (1 << 18) * (10 - speed),
            min_posterization_input: u32::from(speed >= 8),
            fast_palette: speed >= 7,
            use_dither_map,
            use_contrast_maps: speed <= 7 || use_dither_map,
        }
    }
}

pub fn gamma_lut(gamma: f64) -> [f32; 256] {
    std::array::from_fn(|i| (i as f64 / 255.0).powf(INTERNAL_GAMMA / gamma) as f32)
}

pub fn to_f(lut: &[f32; 256], px: Color) -> FPixel {
    let a = f32::from(px.a) / 255.0;
    FPixel {
        a,
        r: lut[usize::from(px.r)] * a,
        g: lut[usize::from(px.g)] * a,
        b: lut[usize::from(px.b)] * a,
    }
}

fn to_rgb(gamma: f32, px: FPixel) -> Color {
    if px.a < 1.0 / 256.0 {
        return Color::default();
    }
    let e = (f64::from(gamma) / INTERNAL_GAMMA) as f32;
    let byte = |v: f32| if v >= 255.0 { 255 } else { v as u8 };
    Color {
        r: byte((px.r / px.a).powf(e) * 256.0),
        g: byte((px.g / px.a).powf(e) * 256.0),
        b: byte((px.b / px.a).powf(e) * 256.0),
        a: byte(px.a * 256.0),
    }
}

/// `colordifference` (SSE build without SSE4.1: lanes summed as `g + (r + b)`).
pub fn colordifference(px: FPixel, py: FPixel) -> f32 {
    let alphas = py.a - px.a;
    let ch = |x: f32, y: f32| {
        let black = x - y;
        let white = black + alphas;
        white * white + black * black
    };
    ch(px.g, py.g) + (ch(px.r, py.r) + ch(px.b, py.b))
}

fn min_colordifference(px: FPixel, py: FPixel) -> f32 {
    let alphas = f64::from(py.a - px.a);
    let ch = |x: f32, y: f32| {
        let black = f64::from(x) - f64::from(y);
        let white = black + alphas;
        (black * black).min(white * white) * 2.0
    };
    (ch(px.r, py.r) + ch(px.g, py.g) + ch(px.b, py.b)) as f32
}

/// The UCRT `qsort` (quicksort, median of three, selection sort below 9 elements), whose
/// order with equal or inconsistent comparisons libimagequant's output depends on.
pub fn ms_qsort<T>(v: &mut [T], cmp: impl Fn(&T, &T) -> i32) {
    fn shortsort<T>(v: &mut [T], lo: isize, mut hi: isize, cmp: &impl Fn(&T, &T) -> i32) {
        while hi > lo {
            let mut max = lo;
            let mut p = lo + 1;
            while p <= hi {
                if cmp(&v[p as usize], &v[max as usize]) > 0 {
                    max = p;
                }
                p += 1;
            }
            v.swap(max as usize, hi as usize);
            hi -= 1;
        }
    }
    if v.len() < 2 {
        return;
    }
    let c = |v: &[T], a: isize, b: isize| cmp(&v[a as usize], &v[b as usize]);
    let mut stack: Vec<(isize, isize)> = Vec::new();
    let (mut lo, mut hi) = (0isize, v.len() as isize - 1);
    loop {
        let size = hi - lo + 1;
        if size <= 8 {
            shortsort(v, lo, hi, &cmp);
        } else {
            let mut mid = lo + size / 2;
            if c(v, lo, mid) > 0 {
                v.swap(lo as usize, mid as usize);
            }
            if c(v, lo, hi) > 0 {
                v.swap(lo as usize, hi as usize);
            }
            if c(v, mid, hi) > 0 {
                v.swap(mid as usize, hi as usize);
            }
            let (mut loguy, mut higuy) = (lo, hi);
            loop {
                if mid > loguy {
                    loop {
                        loguy += 1;
                        if !(loguy < mid && c(v, loguy, mid) <= 0) {
                            break;
                        }
                    }
                }
                if mid <= loguy {
                    loop {
                        loguy += 1;
                        if !(loguy <= hi && c(v, loguy, mid) <= 0) {
                            break;
                        }
                    }
                }
                loop {
                    higuy -= 1;
                    if !(higuy > mid && c(v, higuy, mid) > 0) {
                        break;
                    }
                }
                if higuy < loguy {
                    break;
                }
                v.swap(loguy as usize, higuy as usize);
                if mid == higuy {
                    mid = loguy;
                }
            }
            higuy += 1;
            if mid < higuy {
                loop {
                    higuy -= 1;
                    if !(higuy > mid && c(v, higuy, mid) == 0) {
                        break;
                    }
                }
            }
            if mid >= higuy {
                loop {
                    higuy -= 1;
                    if !(higuy > lo && c(v, higuy, mid) == 0) {
                        break;
                    }
                }
            }
            if higuy - lo >= hi - loguy {
                if lo < higuy {
                    stack.push((lo, higuy));
                }
                if loguy < hi {
                    lo = loguy;
                    continue;
                }
            } else {
                if loguy < hi {
                    stack.push((loguy, hi));
                }
                if lo < higuy {
                    hi = higuy;
                    continue;
                }
            }
        }
        match stack.pop() {
            Some((l, h)) => (lo, hi) = (l, h),
            None => return,
        }
    }
}

/// The UCRT `rand` after `srand(seed)`.
struct Rand(u32);

impl Rand {
    fn next(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.0 >> 16) & 0x7fff) as i32
    }
}

#[derive(Clone, Copy, Default)]
struct HistItem {
    acolor: FPixel,
    adjusted_weight: f32,
    perceptual_weight: f32,
    color_weight: f32,
    /// C's `tmp` union: `sort_value`, whose low byte is `likely_colormap_index`.
    sort_value: u32,
}

impl HistItem {
    fn likely(&self) -> usize {
        (self.sort_value & 0xFF) as usize
    }

    fn set_likely(&mut self, i: usize) {
        self.sort_value = (self.sort_value & !0xFF) | (i as u32 & 0xFF);
    }
}

struct Histogram {
    achv: Vec<HistItem>,
    total_perceptual_weight: f64,
    ignorebits: u32,
}

#[derive(Clone, Copy, Default, Debug)]
pub struct MapItem {
    pub acolor: FPixel,
    pub popularity: f32,
    /// A fixed colour: Voronoi iteration never moves it.
    pub fixed: bool,
}

#[derive(Clone, Debug)]
pub struct Colormap {
    pub palette: Vec<MapItem>,
    subset: Option<Vec<MapItem>>,
}

/// An image as `liq_image_create_rgba` sees it, with the fixed colours added to it.
pub struct Image<'a> {
    pub pixels: &'a [Color],
    pub width: usize,
    pub height: usize,
    pub fixed: Vec<FPixel>,
    pub lut: [f32; 256],
    noise: Option<Vec<u8>>,
    edges: Option<Vec<u8>>,
    dither_map: Option<Vec<u8>>,
}

impl<'a> Image<'a> {
    pub fn new(pixels: &'a [Color], width: usize, height: usize) -> Self {
        Image {
            pixels,
            width,
            height,
            fixed: Vec::new(),
            lut: gamma_lut(GAMMA),
            noise: None,
            edges: None,
            dither_map: None,
        }
    }

    /// `liq_image_get_row_f(row)`.
    fn row_f(&self, row: usize) -> Vec<FPixel> {
        self.pixels[row * self.width..(row + 1) * self.width]
            .iter()
            .map(|&p| to_f(&self.lut, p))
            .collect()
    }

    /// `liq_image_add_fixed_color`.
    pub fn add_fixed_color(&mut self, c: Color) {
        if self.fixed.len() <= 255 {
            self.fixed.push(to_f(&self.lut, c));
        }
    }
}

/// `pam_computeacolorhash` over all rows, then `pam_acolorhashtoacolorhist`. `None` when the
/// image has too many colours for `ignorebits`.
fn histogram_at(img: &Image, ignorebits: u32, maxcolors: u32) -> Option<Histogram> {
    let surface = (img.width * img.height) as u32;
    let estimated = maxcolors.min(surface / (ignorebits + if surface > 512 * 512 { 5 } else { 4 }));
    let hash_size: u32 = if estimated < 66000 {
        6673
    } else if estimated < 200_000 {
        12011
    } else {
        24019
    };
    let channel_mask = 255u32 >> ignorebits << ignorebits;
    let channel_hmask = (255u32 >> ignorebits) ^ 0xFF;
    let posterize_mask = channel_mask << 24 | channel_mask << 16 | channel_mask << 8 | channel_mask;
    let posterize_high_mask =
        channel_hmask << 24 | channel_hmask << 16 | channel_hmask << 8 | channel_hmask;
    // Each bucket: (colour, weight) in insertion order, and the capacity of its overflow array
    // (the first two colours are stored inline in C).
    let mut buckets: Vec<(Vec<(u32, f32)>, u32)> = vec![(Vec::new(), 0); hash_size as usize];
    let mut colors = 0u32;
    for (i, p) in img.pixels.iter().enumerate() {
        // The noise map weighs colours by importance (flat areas count more).
        let boost = img
            .noise
            .as_ref()
            .map_or(1.0, |n| (0.5f64 + f64::from(n[i]) / 255.0) as f32);
        let l = u32::from_le_bytes([p.r, p.g, p.b, p.a]);
        let (l, hash) = if p.a == 0 {
            (0, 0)
        } else {
            let l = (l & posterize_mask) | ((l & posterize_high_mask) >> (8 - ignorebits));
            (l, l % hash_size)
        };
        let (items, capacity) = &mut buckets[hash as usize];
        if let Some(item) = items.iter_mut().find(|(c, _)| *c == l) {
            item.1 += boost;
            continue;
        }
        let i = items.len().saturating_sub(2) as u32;
        if items.len() >= 2 && i >= *capacity {
            colors += 1;
            if colors > maxcolors {
                return None;
            }
            *capacity = if *capacity == 0 {
                8
            } else {
                *capacity * 2 + 16
            };
        } else {
            colors += 1;
        }
        items.push((l, boost));
    }
    let max_perceptual_weight = 0.1f32 * img.width as f32 * img.height as f32;
    let mut total = 0f64;
    let mut achv = Vec::with_capacity(colors as usize);
    for (items, _) in &buckets {
        for &(l, w) in items {
            let [r, g, b, a] = l.to_le_bytes();
            let w = w.min(max_perceptual_weight);
            total += f64::from(w);
            achv.push(HistItem {
                acolor: to_f(&img.lut, Color { r, g, b, a }),
                adjusted_weight: w,
                perceptual_weight: w,
                ..HistItem::default()
            });
        }
    }
    Some(Histogram {
        achv,
        total_perceptual_weight: total,
        ignorebits,
    })
}

/// `get_histogram`, then `remove_fixed_colors_from_histogram` (target_mse 0).
fn get_histogram(img: &mut Image, attr: &Attr) -> Histogram {
    if img.noise.is_none() && attr.use_contrast_maps {
        contrast_maps(img);
    }
    let mut ignorebits = attr.min_posterization_input;
    let mut hist = loop {
        if let Some(h) = histogram_at(img, ignorebits, attr.max_histogram_entries) {
            break h;
        }
        ignorebits += 1;
    };
    img.noise = None;
    let max_difference = (0.0f64).max(2.0 / 256.0 / 256.0) as f32;
    if !img.fixed.is_empty() {
        let mut j = 0isize;
        while j < hist.achv.len() as isize {
            for f in &img.fixed {
                if colordifference(hist.achv[j as usize].acolor, *f) < max_difference {
                    hist.achv.swap_remove(j as usize);
                    j -= 1;
                    break;
                }
            }
            j += 1;
        }
    }
    hist
}

fn fmax(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

fn fmin(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

/// `liq_max3` / `liq_min3`: the max (min) of each pixel and its 4 neighbours.
fn morph3(src: &[u8], dst: &mut [u8], width: usize, height: usize, f: fn(u8, u8) -> u8) {
    let mut o = 0;
    for j in 0..height {
        let row = &src[j * width..];
        let prevrow = &src[j.saturating_sub(1) * width..];
        let nextrow = &src[(height - 1).min(j + 1) * width..];
        let (mut curr, mut next) = (row[0], row[0]);
        for i in 0..width - 1 {
            let prev = curr;
            curr = next;
            next = row[i + 1];
            let t1 = f(prev, next);
            let t2 = f(nextrow[i], prevrow[i]);
            dst[o] = f(curr, f(t1, t2));
            o += 1;
        }
        let t1 = f(curr, next);
        let t2 = f(nextrow[width - 1], prevrow[width - 1]);
        dst[o] = f(t1, t2);
        o += 1;
    }
}

/// `transposing_1d_blur`: a horizontal box blur written transposed.
fn transposing_1d_blur(src: &[u8], dst: &mut [u8], width: usize, height: usize, size: usize) {
    let div = (size * 2) as u32;
    for j in 0..height {
        let row = &src[j * width..(j + 1) * width];
        let px = |i: usize| u32::from(row[i]);
        let mut sum = px(0).wrapping_mul(size as u32);
        for i in 0..size {
            sum = sum.wrapping_add(px(i));
        }
        for i in 0..size {
            sum = sum.wrapping_sub(px(0)).wrapping_add(px(i + size));
            dst[i * height + j] = (sum / div) as u8;
        }
        for i in size..width - size {
            sum = sum.wrapping_sub(px(i - size)).wrapping_add(px(i + size));
            dst[i * height + j] = (sum / div) as u8;
        }
        for i in width - size..width {
            sum = sum.wrapping_sub(px(i - size)).wrapping_add(px(width - 1));
            dst[i * height + j] = (sum / div) as u8;
        }
    }
}

/// `liq_blur(src, tmp, dst = src, ...)`.
fn blur(buf: &mut [u8], tmp: &mut [u8], width: usize, height: usize, size: usize) {
    if width < 2 * size + 1 || height < 2 * size + 1 {
        return;
    }
    transposing_1d_blur(buf, tmp, width, height, size);
    transposing_1d_blur(tmp, buf, height, width, size);
}

/// `contrast_maps`: `noise` (1 flat, 0 noisy, no edges) and `edges` (noise with edges).
fn contrast_maps(img: &mut Image) {
    let (cols, rows) = (img.width, img.height);
    if cols < 4 || rows < 4 || 3 * cols * rows > HIGH_MEMORY_LIMIT {
        return;
    }
    // Above this size C converts rows into one shared buffer, so the previous, current and
    // next row pointers all see the row read last.
    let low_memory = cols * rows > HIGH_MEMORY_LIMIT / 16;
    let mut noise = vec![0u8; cols * rows];
    let mut edges = vec![0u8; cols * rows];
    let mut tmp = vec![0u8; cols * rows];
    let mut curr_row = img.row_f(0);
    let mut prev_row;
    let mut next_row = curr_row.clone();
    for j in 0..rows {
        prev_row = curr_row;
        curr_row = next_row;
        next_row = img.row_f((rows - 1).min(j + 1));
        if low_memory {
            prev_row = next_row.clone();
            curr_row = next_row.clone();
        }
        let (mut curr, mut next) = (curr_row[0], curr_row[0]);
        for i in 0..cols {
            let prev = curr;
            curr = next;
            next = curr_row[(cols - 1).min(i + 1)];
            let d = |p: f32, n: f32, c: f32| (p + n - c * 2.0).abs();
            let a = d(prev.a, next.a, curr.a);
            let r = d(prev.r, next.r, curr.r);
            let g = d(prev.g, next.g, curr.g);
            let b = d(prev.b, next.b, curr.b);
            let (prevl, nextl) = (prev_row[i], next_row[i]);
            let a1 = d(prevl.a, nextl.a, curr.a);
            let r1 = d(prevl.r, nextl.r, curr.r);
            let g1 = d(prevl.g, nextl.g, curr.g);
            let b1 = d(prevl.b, nextl.b, curr.b);
            let horiz = fmax(fmax(a, r), fmax(g, b));
            let vert = fmax(fmax(a1, r1), fmax(g1, b1));
            let edge = fmax(horiz, vert);
            let mut z = edge - (horiz - vert).abs() * 0.5;
            z = 1.0 - fmax(z, fmin(horiz, vert));
            z *= z;
            z *= z;
            z *= 256.0;
            noise[j * cols + i] = if z < 256.0 { z as u8 } else { 255 };
            let z = (1.0 - edge) * 256.0;
            // C converts a negative float to unsigned char through a 32-bit int.
            edges[j * cols + i] = if z < 256.0 { z as i32 as u8 } else { 255 };
        }
    }
    let max = |a: u8, b: u8| a.max(b);
    let min = |a: u8, b: u8| a.min(b);
    morph3(&noise, &mut tmp, cols, rows, max);
    morph3(&tmp, &mut noise, cols, rows, max);
    blur(&mut noise, &mut tmp, cols, rows, 3);
    morph3(&noise, &mut tmp, cols, rows, max);
    morph3(&tmp, &mut noise, cols, rows, min);
    morph3(&noise, &mut tmp, cols, rows, min);
    morph3(&tmp, &mut noise, cols, rows, min);
    morph3(&edges, &mut tmp, cols, rows, min);
    morph3(&tmp, &mut edges, cols, rows, max);
    for (e, &n) in edges.iter_mut().zip(&noise) {
        *e = n.min(*e);
    }
    img.noise = Some(noise);
    img.edges = Some(edges);
}

/// `update_dither_map`: less dithering where runs of the same index (with the pixels above and
/// below) are long.
fn update_dither_map(index: &[u8], img: &mut Image) {
    let (width, height) = (img.width, img.height);
    let Some(mut edges) = img.edges.take() else {
        return;
    };
    for row in 0..height {
        let at = |r: usize, c: usize| index[r * width + c];
        let mut lastpixel = at(row, 0);
        let mut lastcol = 0usize;
        for col in 1..width {
            let px = at(row, col);
            if px != lastpixel || col == width - 1 {
                let mut neighbor_count = 2.5f32 + col as f32 - lastcol as f32;
                for i in lastcol..col {
                    if row > 0 && at(row - 1, i) == lastpixel {
                        neighbor_count += 1.0;
                    }
                    if row < height - 1 && at(row + 1, i) == lastpixel {
                        neighbor_count += 1.0;
                    }
                }
                while lastcol <= col {
                    let mut e = f32::from(edges[row * width + lastcol]) / 255.0;
                    e *= 1.0 - 2.5 / neighbor_count;
                    edges[row * width + lastcol] = (e * 255.0) as u8;
                    lastcol += 1;
                }
                lastpixel = px;
            }
        }
    }
    img.dither_map = Some(edges);
}

fn averagepixels(achv: &[HistItem], min_opaque_val: f32, center: FPixel) -> FPixel {
    let (mut r, mut g, mut b, mut a, mut new_a, mut sum, mut maxa) =
        (0f32, 0f32, 0f32, 0f32, 0f32, 0f32, 0f32);
    for h in achv {
        new_a += h.acolor.a * h.adjusted_weight;
        sum += h.adjusted_weight;
        if h.acolor.a > maxa {
            maxa = h.acolor.a;
        }
    }
    if sum != 0.0 {
        new_a /= sum;
    }
    if new_a >= min_opaque_val && f64::from(maxa) >= 255.0 / 256.0 {
        new_a = 1.0;
    }
    sum = 0.0;
    for h in achv.iter().rev() {
        let mut px = h.acolor;
        let mut weight = 1.0f32;
        let tmp = center.r - px.r;
        weight += tmp * tmp;
        let tmp = center.g - px.g;
        weight += tmp * tmp;
        let tmp = center.b - px.b;
        weight += tmp * tmp;
        weight *= h.adjusted_weight;
        sum += weight;
        if px.a != 0.0 {
            px.r /= px.a;
            px.g /= px.a;
            px.b /= px.a;
        }
        r += px.r * new_a * weight;
        g += px.g * new_a * weight;
        b += px.b * new_a * weight;
        a += new_a * weight;
    }
    if sum != 0.0 {
        a /= sum;
        r /= sum;
        g /= sum;
        b /= sum;
    }
    FPixel { a, r, g, b }
}

#[derive(Clone, Copy, Default)]
struct Box {
    color: FPixel,
    variance: FPixel,
    sum: f64,
    total_error: f64,
    max_error: f64,
    ind: usize,
    colors: usize,
}

fn variance_diff(val: f64, good_enough: f64) -> f64 {
    let val = val * val;
    if val < good_enough * good_enough {
        val * 0.25
    } else {
        val
    }
}

fn box_variance(achv: &[HistItem], b: &Box) -> FPixel {
    let mean = b.color;
    let (mut va, mut vr, mut vg, mut vb) = (0f64, 0f64, 0f64, 0f64);
    for h in &achv[b.ind..b.ind + b.colors] {
        let px = h.acolor;
        let weight = f64::from(h.adjusted_weight);
        va += variance_diff(f64::from(mean.a - px.a), 2.0 / 256.0) * weight;
        vr += variance_diff(f64::from(mean.r - px.r), 1.0 / 256.0) * weight;
        vg += variance_diff(f64::from(mean.g - px.g), 1.0 / 256.0) * weight;
        vb += variance_diff(f64::from(mean.b - px.b), 1.0 / 256.0) * weight;
    }
    FPixel {
        a: (va * (4.0 / 16.0)) as f32,
        r: (vr * (7.0 / 16.0)) as f32,
        g: (vg * (9.0 / 16.0)) as f32,
        b: (vb * (5.0 / 16.0)) as f32,
    }
}

fn box_max_error(achv: &[HistItem], b: &Box) -> f64 {
    let mut max_error = 0f64;
    for h in &achv[b.ind..b.ind + b.colors] {
        let diff = f64::from(colordifference(b.color, h.acolor));
        if diff > max_error {
            max_error = diff;
        }
    }
    max_error
}

fn qsort_pivot(base: &[HistItem]) -> usize {
    let len = base.len();
    if len < 32 {
        return len / 2;
    }
    let (aidx, bidx, cidx) = (8, len / 2, len - 1);
    let (a, b, c) = (
        base[aidx].sort_value,
        base[bidx].sort_value,
        base[cidx].sort_value,
    );
    if a < b {
        if b < c {
            bidx
        } else if a < c {
            cidx
        } else {
            aidx
        }
    } else if b > c {
        bidx
    } else if a < c {
        aidx
    } else {
        cidx
    }
}

fn qsort_partition(base: &mut [HistItem]) -> usize {
    let len = base.len();
    let (mut l, mut r) = (1usize, len);
    if len >= 8 {
        let p = qsort_pivot(base);
        base.swap(0, p);
    }
    let pivot_value = base[0].sort_value;
    while l < r {
        if base[l].sort_value >= pivot_value {
            l += 1;
        } else {
            loop {
                r -= 1;
                if !(l < r && base[r].sort_value <= pivot_value) {
                    break;
                }
            }
            base.swap(l, r);
        }
    }
    l -= 1;
    base.swap(0, l);
    l
}

/// Quickselect so that `sort_start` is in place.
fn hist_item_sort_range(mut base: &mut [HistItem], mut sort_start: usize) {
    loop {
        let l = qsort_partition(base);
        let r = l + 1;
        if l > 0 && sort_start < l {
            base = &mut base[..l];
        } else if r < base.len() && sort_start > r {
            base = &mut base[r..];
            sort_start -= r;
        } else {
            break;
        }
    }
}

fn hist_item_sort_halfvar(mut base: &mut [HistItem], mut halfvar: f64) -> usize {
    let mut base_idx = 0;
    loop {
        let l = qsort_partition(base);
        let r = l + 1;
        let mut tmpsum = 0f64;
        let mut t = 0;
        while t <= l && tmpsum < halfvar {
            tmpsum += f64::from(base[t].color_weight);
            t += 1;
        }
        if tmpsum >= halfvar {
            if l > 0 {
                base = &mut base[..l];
                continue;
            }
            return base_idx;
        }
        halfvar -= tmpsum;
        if base.len() > r {
            base = &mut base[r..];
            base_idx += r;
        } else {
            return base_idx + base.len();
        }
    }
}

fn get_median(b: &Box, achv: &mut [HistItem]) -> FPixel {
    let median_start = (b.colors - 1) / 2;
    hist_item_sort_range(&mut achv[b.ind..b.ind + b.colors], median_start);
    if b.colors & 1 != 0 {
        return achv[b.ind + median_start].acolor;
    }
    averagepixels(
        &achv[b.ind + median_start..b.ind + median_start + 2],
        1.0,
        FPixel {
            a: 0.5,
            r: 0.5,
            g: 0.5,
            b: 0.5,
        },
    )
}

fn color_weight(median: FPixel, h: &HistItem) -> f64 {
    let mut diff = colordifference(median, h.acolor);
    if diff < 2.0 / 256.0 / 256.0 {
        diff /= 2.0;
    }
    f64::from(diff).sqrt() * ((1.0 + f64::from(h.adjusted_weight)).sqrt() - 1.0)
}

fn channel(p: &FPixel, i: usize) -> f32 {
    [p.a, p.r, p.g, p.b][i]
}

fn prepare_sort(b: &Box, achv: &mut [HistItem]) -> f64 {
    let v = b.variance;
    let mut channels = [(1usize, v.r), (2, v.g), (3, v.b), (0, v.a)];
    ms_qsort(&mut channels, |x, y| {
        if x.1 > y.1 {
            -1
        } else if x.1 < y.1 {
            1
        } else {
            0
        }
    });
    for h in &mut achv[b.ind..b.ind + b.colors] {
        let c = |k: usize| f64::from(channel(&h.acolor, channels[k].0));
        h.sort_value = ((c(0) * 65535.0) as u32).wrapping_shl(16)
            | ((c(2) + c(1) / 2.0 + c(3) / 4.0) * 65535.0) as u32;
    }
    let median = get_median(b, achv);
    let mut totalvar = 0f64;
    for h in &mut achv[b.ind..b.ind + b.colors] {
        h.color_weight = color_weight(median, h) as f32;
        totalvar += f64::from(h.color_weight);
    }
    totalvar / 2.0
}

fn best_splittable_box(bv: &[Box], max_mse: f64) -> Option<usize> {
    let mut bi = None;
    let mut maxsum = 0f64;
    for (i, b) in bv.iter().enumerate() {
        if b.colors < 2 {
            continue;
        }
        let cv = f64::from(b.variance.r.max(b.variance.g.max(b.variance.b)));
        let mut thissum = b.sum * f64::from(b.variance.a).max(cv);
        if b.max_error > max_mse {
            thissum = thissum * b.max_error / max_mse;
        }
        if thissum > maxsum {
            maxsum = thissum;
            bi = Some(i);
        }
    }
    bi
}

fn box_error(b: &Box, achv: &[HistItem]) -> f64 {
    let mut total = 0f64;
    for h in &achv[b.ind..b.ind + b.colors] {
        total += f64::from(colordifference(b.color, h.acolor) * h.perceptual_weight);
    }
    total
}

fn total_box_error_below_target(target_mse: f64, bv: &mut [Box], hist: &Histogram) -> bool {
    let target_mse = target_mse * hist.total_perceptual_weight;
    let mut total = 0f64;
    for b in bv.iter() {
        if b.total_error >= 0.0 {
            total += b.total_error;
        }
        if total > target_mse {
            return false;
        }
    }
    for b in bv.iter_mut() {
        if b.total_error < 0.0 {
            b.total_error = box_error(b, &hist.achv);
            total += b.total_error;
        }
        if total > target_mse {
            return false;
        }
    }
    true
}

fn colormap_from_boxes(bv: &[Box], achv: &[HistItem]) -> Vec<MapItem> {
    bv.iter()
        .map(|b| {
            let mut popularity = 0f32;
            for h in &achv[b.ind..b.ind + b.colors] {
                popularity += h.perceptual_weight;
            }
            MapItem {
                acolor: b.color,
                popularity,
                fixed: false,
            }
        })
        .collect()
}

/// `adjust_histogram`: weigh colours by their distance from their box's colour (for the
/// feedback loop) and remember the box as each colour's likely palette entry.
fn adjust_histogram(achv: &mut [HistItem], palette: &[MapItem], bv: &[Box]) {
    for (bi, b) in bv.iter().enumerate() {
        for h in &mut achv[b.ind..b.ind + b.colors] {
            let d = f64::from(colordifference(palette[bi].acolor, h.acolor)) / 4.0;
            h.adjusted_weight = (f64::from(h.adjusted_weight) * (1.0 + d).sqrt()) as f32;
            h.set_likely(bi);
        }
    }
}

fn new_box(achv: &[HistItem], ind: usize, colors: usize, sum: f64, center: FPixel) -> Box {
    let mut b = Box {
        ind,
        colors,
        sum,
        total_error: -1.0,
        color: averagepixels(&achv[ind..ind + colors], 1.0, center),
        ..Box::default()
    };
    b.variance = box_variance(achv, &b);
    b.max_error = box_max_error(achv, &b);
    b
}

fn mediancut(hist: &mut Histogram, newcolors: usize, target_mse: f64, max_mse: f64) -> Colormap {
    let mut sum = 0f64;
    for h in &hist.achv {
        sum += f64::from(h.adjusted_weight);
    }
    let half = FPixel {
        a: 0.5,
        r: 0.5,
        g: 0.5,
        b: 0.5,
    };
    let mut bv = vec![new_box(&hist.achv, 0, hist.achv.len(), sum, half)];
    let mut subset = None;
    let subset_size = (newcolors as f32).powf(0.7).ceil() as usize;
    while bv.len() < newcolors {
        if bv.len() == subset_size {
            subset = Some(colormap_from_boxes(&bv, &hist.achv));
        }
        let current_max_mse = max_mse + (bv.len() as f64 / newcolors as f64) * 16.0 * max_mse;
        let Some(bi) = best_splittable_box(&bv, current_max_mse) else {
            break;
        };
        let (indx, clrs) = (bv[bi].ind, bv[bi].colors);
        let halfvar = prepare_sort(&bv[bi], &mut hist.achv);
        let break_at = hist_item_sort_halfvar(&mut hist.achv[indx..indx + clrs], halfvar);
        let break_at = (clrs - 1).min(break_at + 1);
        let sm = bv[bi].sum;
        let mut lowersum = 0f64;
        for h in &hist.achv[indx..indx + break_at] {
            lowersum += f64::from(h.adjusted_weight);
        }
        let previous_center = bv[bi].color;
        bv[bi] = new_box(&hist.achv, indx, break_at, lowersum, previous_center);
        bv.push(new_box(
            &hist.achv,
            indx + break_at,
            clrs - break_at,
            sm - lowersum,
            previous_center,
        ));
        if total_box_error_below_target(target_mse, &mut bv, hist) {
            break;
        }
    }
    let palette = colormap_from_boxes(&bv, &hist.achv);
    adjust_histogram(&mut hist.achv, &palette, &bv);
    Colormap { palette, subset }
}

fn add_fixed_colors(
    palette: Option<Colormap>,
    fixed: &[FPixel],
    max_colors: usize,
) -> Option<Colormap> {
    if fixed.is_empty() {
        return palette;
    }
    let mut items = Vec::new();
    if let Some(p) = &palette
        && fixed.len() < max_colors
    {
        items.extend(
            p.palette
                .iter()
                .take(p.palette.len().min(max_colors - fixed.len())),
        );
    }
    items.extend(fixed.iter().take(max_colors).map(|&acolor| MapItem {
        acolor,
        popularity: 0.0,
        fixed: true,
    }));
    Some(Colormap {
        palette: items,
        subset: None,
    })
}

fn sort_palette(map: &mut Colormap) {
    let p = &mut map.palette;
    let mut num_transparent = 0;
    let mut i = 0;
    while i < p.len() {
        if f64::from(p[i].acolor.a) < 255.0 / 256.0 {
            if i != num_transparent {
                p.swap(num_transparent, i);
                i -= 1;
            }
            num_transparent += 1;
        }
        i += 1;
    }
    let popularity = |a: &MapItem, b: &MapItem| if a.popularity > b.popularity { -1 } else { 1 };
    ms_qsort(&mut p[..num_transparent], popularity);
    ms_qsort(&mut p[num_transparent..], popularity);
    if p.len() > 16 {
        p.swap(7, 1);
        p.swap(8, 2);
        p.swap(9, 3);
    }
}

/// `viter_state`.
#[derive(Clone, Copy, Default)]
struct ViterState {
    a: f64,
    r: f64,
    g: f64,
    b: f64,
    total: f64,
}

fn viter_update_color(avg: &mut [ViterState], acolor: FPixel, value: f32, matched: usize) {
    let s = &mut avg[matched];
    s.a += f64::from(acolor.a * value);
    s.r += f64::from(acolor.r * value);
    s.g += f64::from(acolor.g * value);
    s.b += f64::from(acolor.b * value);
    s.total += f64::from(value);
}

fn viter_finalize(map: &mut Colormap, avg: &[ViterState]) {
    for (i, (item, s)) in map.palette.iter_mut().zip(avg).enumerate() {
        let mut total = s.total;
        if total != 0.0 && !item.fixed {
            item.acolor = FPixel {
                a: (s.a / total) as f32,
                r: (s.r / total) as f32,
                g: (s.g / total) as f32,
                b: (s.b / total) as f32,
            };
        } else {
            total = i as f64 / 1024.0;
        }
        item.popularity = total as f32;
    }
}

/// `viter_do_iteration`: move each palette colour to the mean of the histogram colours it
/// matches; with `adjust`, `adjust_histogram_callback` reweighs poorly matched colours.
fn viter_do_iteration(hist: &mut Histogram, map: &mut Colormap, adjust: bool, fast: bool) -> f64 {
    let mut avg = vec![ViterState::default(); map.palette.len()];
    let n = Nearest::new(map, fast);
    let mut total_diff = 0f64;
    for h in &mut hist.achv {
        let (matched, diff) = n.search(h.acolor, h.likely());
        h.set_likely(matched);
        total_diff += f64::from(diff * h.perceptual_weight);
        viter_update_color(&mut avg, h.acolor, h.perceptual_weight, matched);
        if adjust {
            h.adjusted_weight = (h.perceptual_weight + h.adjusted_weight) * (1.0f32 + diff).sqrt();
        }
    }
    viter_finalize(map, &avg);
    total_diff / hist.total_perceptual_weight
}

/// `find_best_palette` (max_mse 1e20, target_mse 0, no posterization): mediancut repeated
/// with feedback from Voronoi iteration. The error is -1 when no trial ran.
fn find_best_palette(
    hist: &mut Histogram,
    attr: &Attr,
    max_mse: f64,
    fixed: &[FPixel],
) -> (Option<Colormap>, f64) {
    let mut max_colors = MAX_COLORS;
    let target_mse = max_mse.min(0f64.max((1.0f64 / 1024.0).powi(2)));
    let mut feedback_loop_trials = attr.feedback_loop_trials;
    let mut acolormap: Option<Colormap> = None;
    let mut least_error = MAX_DIFF;
    let mut target_mse_overshoot = if feedback_loop_trials > 0 { 1.05 } else { 1.0 };
    loop {
        let newmap = if !hist.achv.is_empty() && fixed.len() < max_colors {
            Some(mediancut(
                hist,
                max_colors - fixed.len(),
                target_mse * target_mse_overshoot,
                (90.0 / 65536.0f64).max(target_mse).max(least_error) * 1.2,
            ))
        } else {
            feedback_loop_trials = 0;
            None
        };
        let Some(mut newmap) = add_fixed_colors(newmap, fixed, max_colors) else {
            return (None, -1.0);
        };
        if feedback_loop_trials <= 0 {
            return (Some(newmap), -1.0);
        }
        let first_run_of_target_mse = acolormap.is_none() && target_mse > 0.0;
        let total_error = viter_do_iteration(
            hist,
            &mut newmap,
            !first_run_of_target_mse,
            acolormap.is_none() || attr.fast_palette,
        );
        if acolormap.is_none()
            || total_error < least_error
            || (total_error <= target_mse && newmap.palette.len() < max_colors)
        {
            if total_error < target_mse && total_error > 0.0 {
                target_mse_overshoot = (target_mse_overshoot * 1.25).min(target_mse / total_error);
            }
            least_error = total_error;
            max_colors = (newmap.palette.len() + 1).min(max_colors);
            acolormap = Some(newmap);
            feedback_loop_trials -= 1;
        } else {
            for h in &mut hist.achv {
                h.adjusted_weight =
                    (f64::from(h.perceptual_weight + h.adjusted_weight) / 2.0) as f32;
            }
            target_mse_overshoot = 1.0;
            feedback_loop_trials -= 6;
            if total_error > least_error * 4.0 {
                feedback_loop_trials -= 3;
            }
        }
        if feedback_loop_trials <= 0 {
            return (acolormap, least_error);
        }
    }
}

/// `liq_result` (with its `liq_remapping_result`).
#[derive(Clone, Debug)]
pub struct QResult {
    pub palette: Colormap,
    palette_error: f64,
    fast_palette: bool,
    use_dither_map: bool,
    int_palette: Option<Vec<Color>>,
    /// The remapping's palette and rounded palette, after `liq_write_remapped_image`.
    remapping: Option<Vec<Color>>,
    lut: [f32; 256],
}

/// `liq_image_quantize`, quality 0-100.
pub fn quantize(img: &mut Image, attr: &Attr) -> QResult {
    let mut hist = get_histogram(img, attr);
    let fast_palette = attr.fast_palette || hist.ignorebits > 0;
    let few_input_colors = hist.achv.len() + img.fixed.len() <= MAX_COLORS;
    let (palette, palette_error) = if few_input_colors {
        let map = Colormap {
            palette: hist
                .achv
                .iter()
                .map(|h| MapItem {
                    acolor: h.acolor,
                    popularity: h.perceptual_weight,
                    fixed: false,
                })
                .collect(),
            subset: None,
        };
        (add_fixed_colors(Some(map), &img.fixed, MAX_COLORS), 0.0)
    } else {
        let max_mse = MAX_DIFF;
        let (mut map, mut palette_error) = find_best_palette(&mut hist, attr, max_mse, &img.fixed);
        // Voronoi iteration towards a local minimum (max_mse 1e20: never hopeless).
        if let Some(map) = &mut map
            && attr.voronoi_iterations > 0
        {
            if map.palette.len() < 256 {
                for h in &mut hist.achv {
                    if h.likely() >= map.palette.len() {
                        h.set_likely(0);
                    }
                }
            }
            let mut previous_palette_error = MAX_DIFF;
            for i in 0..attr.voronoi_iterations {
                palette_error =
                    viter_do_iteration(&mut hist, map, false, i == 0 || attr.fast_palette);
                if (previous_palette_error - palette_error).abs() < attr.voronoi_iteration_limit {
                    break;
                }
                previous_palette_error = palette_error;
            }
        }
        (map, palette_error)
    };
    // shortcut: an empty histogram and no fixed colours would be a 0-colour map; cgifsave
    // never asks for that (every frame has a pixel, the fake image has fixed colours).
    let mut palette = palette.unwrap_or(Colormap {
        palette: Vec::new(),
        subset: None,
    });
    sort_palette(&mut palette);
    QResult {
        palette,
        palette_error,
        fast_palette,
        use_dither_map: attr.use_dither_map,
        int_palette: None,
        remapping: None,
        lut: gamma_lut(GAMMA),
    }
}

fn set_rounded_palette(map: &mut Colormap, lut: &[f32; 256]) -> Vec<Color> {
    map.palette
        .iter_mut()
        .map(|item| {
            let mut px = to_rgb(GAMMA as f32, item.acolor);
            item.acolor = to_f(lut, px);
            if px.a == 0 {
                (px.r, px.g, px.b) = (b'L', b'i', b'q');
            }
            px
        })
        .collect()
}

impl QResult {
    /// `liq_get_palette`.
    pub fn palette(&mut self) -> Vec<Color> {
        if let Some(p) = &self.remapping {
            return p.clone();
        }
        if self.int_palette.is_none() {
            self.int_palette = Some(set_rounded_palette(&mut self.palette, &self.lut));
        }
        self.int_palette.clone().unwrap_or_default()
    }

    /// `liq_set_dithering_level(1.0)` then `liq_write_remapped_image`: Floyd-Steinberg, with
    /// a dither map when the speed asks for one.
    pub fn remap_dithered(&mut self, img: &mut Image) -> Vec<u8> {
        let mut map = self.palette.clone();
        if img.edges.is_none() && img.dither_map.is_none() && self.use_dither_map {
            contrast_maps(img);
        }
        let mut remapping_error = self.palette_error as f32;
        let generate_dither_map =
            self.use_dither_map && img.edges.is_some() && img.dither_map.is_none();
        let mut remapped = None;
        if generate_dither_map {
            // The last Voronoi iteration: the remapping's palette moves to what it maps.
            let (index, error) = remap_to_palette(img, &mut map, self.fast_palette);
            remapping_error = error;
            update_dither_map(&index, img);
            remapped = Some(index);
        }
        self.remapping = Some(set_rounded_palette(&mut map, &self.lut));
        let max_dither_error =
            (f64::from(remapping_error) * 2.4).max(f64::from(16.0f32 / 256.0)) as f32;
        let dither_map = if self.use_dither_map {
            img.dither_map.as_deref().or(img.edges.as_deref())
        } else {
            None
        };
        remap_floyd(img, &map, max_dither_error, dither_map, remapped, 1.0)
    }
}

/// `remap_to_palette`: nearest colours without dithering, the palette moved to the mean of the
/// pixels each entry maps; returns the indices and the mean error.
fn remap_to_palette(img: &Image, map: &mut Colormap, fast: bool) -> (Vec<u8>, f32) {
    let n = Nearest::new(map, fast);
    let mut avg = vec![ViterState::default(); map.palette.len()];
    let mut out = vec![0u8; img.width * img.height];
    let mut remapping_error = 0f64;
    for row in 0..img.height {
        let mut last_match = 0;
        for (col, px) in img.row_f(row).into_iter().enumerate() {
            let (m, diff) = n.search(px, last_match);
            last_match = m;
            out[row * img.width + col] = m as u8;
            remapping_error += f64::from(diff);
            viter_update_color(&mut avg, px, 1.0, m);
        }
    }
    viter_finalize(map, &avg);
    (
        out,
        (remapping_error / (img.width * img.height) as f64) as f32,
    )
}

struct Head {
    vantage_point: FPixel,
    radius: f32,
    candidates: Vec<(FPixel, usize)>,
}

struct Nearest {
    palette: Vec<FPixel>,
    nearest_other_color_dist: Vec<f32>,
    heads: Vec<Head>,
}

fn build_head(
    px: FPixel,
    map: &[MapItem],
    num_candidates: usize,
    error_margin: f32,
    skip: &mut [bool],
    skipped: &mut usize,
) -> Head {
    let mut colors: Vec<(f32, usize)> = (0..map.len())
        .filter(|&i| !skip[i])
        .map(|i| (colordifference(px, map[i].acolor), i))
        .collect();
    ms_qsort(&mut colors, |a, b| {
        if a.0 > b.0 {
            1
        } else if a.0 < b.0 {
            -1
        } else {
            0
        }
    });
    let n = colors.len().min(num_candidates);
    let candidates: Vec<(FPixel, usize)> = colors[..n]
        .iter()
        .map(|&(_, i)| (map[i].acolor, i))
        .collect();
    // C reads the last candidate even when there is none (unreachable here: the first head
    // always sees every colour).
    let radius = candidates
        .last()
        .map_or(0.0, |&(c, _)| min_colordifference(px, c) / 4.0);
    for &(r, i) in &colors[..n] {
        if r < radius / 4.0 - error_margin {
            skip[i] = true;
            *skipped += 1;
        }
    }
    Head {
        vantage_point: px,
        radius,
        candidates,
    }
}

impl Nearest {
    /// `nearest_init(map, fast)`.
    fn new(map: &Colormap, fast: bool) -> Self {
        let p = &map.palette;
        let owned;
        let subset: &[MapItem] = match &map.subset {
            Some(s) => s,
            None => {
                owned = p[..p.len().div_ceil(4).min(p.len())].to_vec();
                &owned
            }
        };
        let num_vantage_points = if p.len() > 16 {
            (p.len() / if fast { 4 } else { 3 }).min(subset.len())
        } else {
            0
        };
        let nearest_other_color_dist = (0..p.len())
            .map(|i| {
                let mut second_best = MAX_DIFF as f32;
                for j in 0..p.len() {
                    if i == j {
                        continue;
                    }
                    let diff = colordifference(p[i].acolor, p[j].acolor);
                    if diff <= second_best {
                        second_best = diff;
                    }
                }
                second_best / 4.0
            })
            .collect();
        let mut skipped = 0;
        let mut skip = vec![false; p.len()];
        let error_margin = if fast { 0.0 } else { 8.0f32 / 256.0 / 256.0 };
        let mut heads = Vec::new();
        for (h, vantage) in subset.iter().enumerate().take(num_vantage_points) {
            let num_candidates = 1 + (p.len() - skipped) / ((1 + num_vantage_points - h) / 2);
            let head = build_head(
                vantage.acolor,
                p,
                num_candidates,
                error_margin,
                &mut skip,
                &mut skipped,
            );
            if head.candidates.is_empty() {
                break;
            }
            heads.push(head);
        }
        // Fast maps keep the skipped colours out of the fallback too.
        if !fast {
            skip.fill(false);
        }
        let mut fallback = build_head(
            FPixel::default(),
            p,
            p.len(),
            error_margin,
            &mut skip,
            &mut skipped,
        );
        fallback.radius = MAX_DIFF as f32;
        heads.push(fallback);
        Nearest {
            palette: p.iter().map(|m| m.acolor).collect(),
            nearest_other_color_dist,
            heads,
        }
    }

    /// `nearest_search`: the index and its `colordifference`.
    fn search(&self, px: FPixel, likely: usize) -> (usize, f32) {
        let guess_diff = colordifference(self.palette[likely], px);
        if guess_diff < self.nearest_other_color_dist[likely] {
            return (likely, guess_diff);
        }
        for h in &self.heads {
            if colordifference(px, h.vantage_point) <= h.radius {
                let mut ind = 0;
                let mut dist = colordifference(px, h.candidates[0].0);
                for (j, c) in h.candidates.iter().enumerate().skip(1) {
                    let newdist = colordifference(px, c.0);
                    if newdist < dist {
                        dist = newdist;
                        ind = j;
                    }
                }
                return (h.candidates[ind].1, dist);
            }
        }
        unreachable!("the last head has an infinite radius")
    }
}

fn get_dithered_pixel(
    dither_level: f32,
    max_dither_error: f32,
    thiserr: FPixel,
    px: FPixel,
) -> FPixel {
    let sr = thiserr.r * dither_level;
    let sg = thiserr.g * dither_level;
    let sb = thiserr.b * dither_level;
    let sa = thiserr.a * dither_level;
    let mut ratio = 1.0f32;
    for (p, s) in [(px.r, sr), (px.g, sg), (px.b, sb)] {
        if f64::from(p + s) > 1.03 {
            ratio = f64::from(ratio).min((1.03 - f64::from(p)) / f64::from(s)) as f32;
        } else if p + s < 0.0 {
            ratio = ratio.min(p / -s);
        }
    }
    let a = (px.a + sa).clamp(0.0, 1.0);
    let dither_error = sr * sr + sg * sg + sb * sb + sa * sa;
    if dither_error > max_dither_error {
        ratio = (f64::from(ratio) * 0.8) as f32;
    } else if dither_error < 2.0 / 256.0 / 256.0 {
        return px;
    }
    FPixel {
        r: px.r + sr * ratio,
        g: px.g + sg * ratio,
        b: px.b + sb * ratio,
        a,
    }
}

/// `remap_to_palette_floyd`; `remapped` is the undithered remap that guesses each match.
fn remap_floyd(
    img: &Image,
    map: &Colormap,
    max_dither_error: f32,
    dither_map: Option<&[u8]>,
    remapped: Option<Vec<u8>>,
    dither: f32,
) -> Vec<u8> {
    let (rows, cols) = (img.height, img.width);
    let n = Nearest::new(map, false);
    let guessed = remapped.is_some();
    let mut out = remapped.unwrap_or_else(|| vec![0u8; rows * cols]);
    let mut thiserr = vec![FPixel::default(); cols + 2];
    let mut nexterr = vec![FPixel::default(); cols + 2];
    let mut rng = Rand(12345);
    let rand_max = 32767.0f64;
    for e in &mut thiserr {
        let mut next = || ((f64::from(rng.next()) - rand_max / 2.0) / rand_max / 255.0) as f32;
        e.r = next();
        e.g = next();
        e.b = next();
        e.a = next();
    }
    let base = f64::from(dither);
    let mut base = (1.0 - (1.0 - base) * (1.0 - base) * (1.0 - base)) as f32;
    if dither_map.is_some() {
        base = (f64::from(base) * (1.0 / 255.0)) as f32;
    }
    let base = (f64::from(base) * (15.0 / 16.0)) as f32;
    let mut fs_direction = true;
    let mut last_match = 0usize;
    for row in 0..rows {
        nexterr.fill(FPixel::default());
        let mut col = if fs_direction { 0 } else { cols - 1 };
        loop {
            let mut dither_level = base;
            if let Some(d) = dither_map {
                dither_level *= f32::from(d[row * cols + col]);
            }
            let px = to_f(&img.lut, img.pixels[row * cols + col]);
            let spx = get_dithered_pixel(dither_level, max_dither_error, thiserr[col + 1], px);
            let guess = if guessed {
                usize::from(out[row * cols + col])
            } else {
                last_match
            };
            last_match = n.search(spx, guess).0;
            out[row * cols + col] = last_match as u8;
            let xp = map.palette[last_match].acolor;
            let mut err = FPixel {
                r: spx.r - xp.r,
                g: spx.g - xp.g,
                b: spx.b - xp.b,
                a: spx.a - xp.a,
            };
            if err.r * err.r + err.g * err.g + err.b * err.b + err.a * err.a > max_dither_error {
                dither_level = (f64::from(dither_level) * 0.75) as f32;
            }
            let colorimp = (3.0f32 + xp.a) / 4.0 * dither_level;
            err.r *= colorimp;
            err.g *= colorimp;
            err.b *= colorimp;
            err.a *= dither_level;
            let add = |e: &mut FPixel, k: f32| {
                e.a += err.a * k;
                e.r += err.r * k;
                e.g += err.g * k;
                e.b += err.b * k;
            };
            let set = |e: &mut FPixel, k: f32| {
                e.a = err.a * k;
                e.r = err.r * k;
                e.g = err.g * k;
                e.b = err.b * k;
            };
            if fs_direction {
                add(&mut thiserr[col + 2], 7.0 / 16.0);
                set(&mut nexterr[col + 2], 1.0 / 16.0);
                add(&mut nexterr[col + 1], 5.0 / 16.0);
                add(&mut nexterr[col], 3.0 / 16.0);
                col += 1;
                if col >= cols {
                    break;
                }
            } else {
                add(&mut thiserr[col], 7.0 / 16.0);
                set(&mut nexterr[col], 1.0 / 16.0);
                add(&mut nexterr[col + 1], 5.0 / 16.0);
                add(&mut nexterr[col + 2], 3.0 / 16.0);
                if col == 0 {
                    break;
                }
                col -= 1;
            }
        }
        std::mem::swap(&mut thiserr, &mut nexterr);
        fs_direction = !fs_direction;
    }
    out
}

/// `vips__quantise_image_quantize_fixed`: quantise, then requantise a 1x1 transparent image
/// with that palette as fixed colours.
pub fn quantize_fixed(img: &mut Image, attr: &Attr) -> QResult {
    let palette = quantize(img, attr).palette();
    let pixel = [Color::default()];
    let mut fake = Image::new(&pixel, 1, 1);
    for c in palette {
        fake.add_fixed_color(c);
    }
    quantize(&mut fake, attr)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    #[expect(unsafe_code, reason = "calls the C runtime's qsort to check the port")]
    fn qsort_matches_the_c_runtime() {
        unsafe extern "C" fn by_key(a: *const libc::c_void, b: *const libc::c_void) -> i32 {
            // SAFETY: qsort passes pointers into the [u32; 2] array below.
            let (a, b) = unsafe { (*(a as *const [u32; 2]), *(b as *const [u32; 2])) };
            // libimagequant's popularity order: never 0, so ties depend on the algorithm.
            if a[0] > b[0] { -1 } else { 1 }
        }
        let mut rng = Rand(7);
        for len in [2usize, 5, 8, 9, 17, 40, 255, 1000] {
            for spread in [1, 3, 100] {
                let data: Vec<[u32; 2]> = (0..len)
                    .map(|i| [rng.next() as u32 % spread, i as u32])
                    .collect();
                let mut ours = data.clone();
                ms_qsort(&mut ours, |a, b| if a[0] > b[0] { -1 } else { 1 });
                let mut theirs = data.clone();
                // SAFETY: `theirs` is a valid array of `len` 8-byte elements.
                unsafe {
                    libc::qsort(theirs.as_mut_ptr().cast(), len, 8, Some(by_key));
                }
                assert_eq!(ours, theirs, "len {len} spread {spread}");
            }
        }
    }

    #[test]
    fn few_colours_keep_their_palette() {
        let px: Vec<Color> = (0..64)
            .map(|i| Color {
                r: if i < 32 { 200 } else { 10 },
                g: 50,
                b: 90,
                a: 255,
            })
            .collect();
        let mut img = Image::new(&px, 8, 8);
        let mut q = quantize_fixed(&mut img, &Attr::speed(8));
        let pal = q.palette();
        // The 1x1 transparent image adds a transparent entry, sorted first.
        assert_eq!((pal.len(), pal[0].a), (3, 0));
        let idx = q.remap_dithered(&mut img);
        assert!(idx[..32].iter().all(|&i| pal[usize::from(i)].r >= 198));
        assert!(idx[32..].iter().all(|&i| pal[usize::from(i)].r <= 12));
    }
}
