//! libvips 8.18 `cgifsave` (LGPL-2.1-or-later, used here under LGPL-3.0) as Sharp 0.35.5's
//! `gif({ delay, loop, effort })` runs it on RGBA frames without a `gif-palette`: dither 1.0,
//! 8 bits, `interframe_maxerror` 0, `interpalette_maxerror` 3, duplicate frames merged.

use crate::cgif::{self, FrameConfig, Gif};
use crate::liq::{self, Attr, Color, Image, QResult};

const INTERFRAME_MAXERROR: f64 = 0.0;
const INTERPALETTE_MAXERROR: f64 = 3.0;

/// `vips__cgif_compare_palettes`.
fn compare_palettes(new: &[Color], old: &[Color]) -> f64 {
    let mut total = 0f64;
    for n in new {
        let mut best = 255.0 * 255.0 * 3.0f64;
        for o in old {
            if n.a != 0 {
                if o.a == 0 {
                    continue;
                }
                let d = |a: u8, b: u8| f64::from(i32::from(a) - i32::from(b));
                let (rd, gd, bd) = (d(n.r, o.r), d(n.g, o.g), d(n.b, o.b));
                best = best.min(rd * rd + gd * gd + bd * bd);
                if best == 0.0 {
                    break;
                }
            } else if o.a == 0 {
                best = 0.0;
                break;
            }
        }
        total += best;
    }
    (total / (3 * new.len()) as f64).sqrt()
}

#[derive(Clone, Copy, PartialEq)]
enum Trans {
    None,
    Single,
    Row,
}

/// `vips_foreign_save_cgif_set_transparent`: pixels equal to the previous frame become `trans`.
fn set_transparent(old: &mut [u8], new: &[u8], index: &mut [u8], width: usize, trans: u8) {
    let sq_maxerror = (INTERFRAME_MAXERROR * INTERFRAME_MAXERROR) as i32;
    let mut state = Trans::None;
    let (mut trans_count, mut same_count) = (0i32, 0i32);
    let mut start = 0usize;
    for i in 0..index.len() {
        let (o, n) = (&old[i * 4..i * 4 + 4], &new[i * 4..i * 4 + 4]);
        let mut this_trans = false;
        if o[3] == n[3] {
            if o[3] == 0 && n[3] == 0 {
                index[i] = trans;
                this_trans = true;
            } else {
                let d = |k: usize| i32::from(o[k]) - i32::from(n[k]);
                this_trans = d(0) * d(0) + d(1) * d(1) + d(2) * d(2) <= sq_maxerror;
            }
        }
        if i > 0 && index[i - 1] == index[i] {
            same_count += 1;
        } else {
            same_count = 1;
        }
        if !this_trans {
            if state == Trans::Single {
                old[start * 4..i * 4].copy_from_slice(&new[start * 4..i * 4]);
            }
            state = Trans::None;
            trans_count = 0;
        } else {
            let x = i % width;
            trans_count += 1;
            if state == Trans::None {
                if x == 0 {
                    state = Trans::Row;
                } else {
                    start = i;
                    state = Trans::Single;
                }
            } else if state == Trans::Single
                && (trans_count * 2 >= same_count + 32
                    || x == width - 1
                    || index[i] != index[i - 1])
            {
                state = Trans::Row;
                index[start..i].fill(trans);
            }
        }
        match state {
            Trans::Row => index[i] = trans,
            Trans::None => old[i * 4..i * 4 + 4].copy_from_slice(&new[i * 4..i * 4 + 4]),
            Trans::Single => {}
        }
    }
    if state == Trans::Single {
        let end = index.len();
        index[start..end].fill(trans);
    }
}

/// Saves `frames` (each `width * height` RGBA pixels, 4 bytes each) as an animated GIF.
/// `delays` are in milliseconds (none: no delay metadata); `loop_count` is libvips's `loop`
/// (0 = forever, 1 = once); `effort` 1-10 is libimagequant speed `11 - effort`.
pub fn gifsave(
    frames: &[u8],
    width: usize,
    height: usize,
    delays: &[i32],
    loop_count: i32,
    effort: u32,
) -> Result<Vec<u8>, &'static str> {
    let attr = Attr::speed(11 - effort.clamp(1, 10));
    let n_pels = width * height;
    if n_pels == 0 || !frames.len().is_multiple_of(n_pels * 4) {
        return Err("bad frame data");
    }
    if n_pels as u64 > i32::MAX as u64 / 4 || width > 65535 || height > 65535 {
        return Err("frame too large");
    }
    let mut results: Vec<QResult> = Vec::new();
    let (mut global, mut previous): (Option<usize>, Option<usize>) = (None, None);
    let mut previous_frame = vec![0u8; n_pels * 4];
    let mut gif: Option<Gif> = None;
    for (page, frame) in frames.chunks(n_pels * 4).enumerate() {
        let mut bytes = frame.to_vec();
        let mut has_alpha_constraint = false;
        for (i, p) in bytes.chunks_mut(4).enumerate() {
            if p[3] >= 128 {
                p[3] = 255;
            } else {
                p.fill(0);
                if page > 0 && previous_frame[i * 4 + 3] != 0 {
                    has_alpha_constraint = true;
                }
            }
        }
        let pixels: Vec<Color> = bytes
            .chunks(4)
            .map(|p| Color {
                r: p[0],
                g: p[1],
                b: p[2],
                a: p[3],
            })
            .collect();
        let mut image = Image::new(&pixels, width, height);

        // vips_foreign_save_cgif_pick_quantiser (local mode).
        results.push(liq::quantize_fixed(&mut image, &attr));
        let this = results.len() - 1;
        let (chosen, use_local) = match (global, previous) {
            (Some(g), Some(p)) => {
                let global_pal = results[g].palette();
                let this_pal = results[this].palette();
                let prev_pal = results[p].palette();
                let global_diff = compare_palettes(&this_pal, &global_pal);
                let prev_diff = if p == g {
                    global_diff
                } else {
                    compare_palettes(&this_pal, &prev_pal)
                };
                if global_diff <= prev_diff && global_diff < INTERPALETTE_MAXERROR {
                    (g, false)
                } else if prev_diff < INTERPALETTE_MAXERROR {
                    (p, true)
                } else {
                    (this, true)
                }
            }
            _ => {
                global = Some(this);
                (this, false)
            }
        };
        previous = Some(chosen);

        let lp = results[chosen].palette();
        let has_transparency = lp[0].a == 0;
        let n_colours = lp.len();
        let palette_rgb: Vec<u8> = lp.iter().flat_map(|c| [c.r, c.g, c.b]).collect();
        let mut index = results[chosen].remap_dithered(&mut image);

        let gif = gif.get_or_insert_with(|| {
            let attr = cgif::ATTR_IS_ANIMATED
                | if loop_count == 1 {
                    cgif::ATTR_NO_LOOP
                } else {
                    0
                };
            let loops = if loop_count > 1 {
                loop_count - 1
            } else {
                loop_count
            };
            Gif::new(
                width as u16,
                height as u16,
                &palette_rgb,
                attr,
                loops as u16,
            )
        });
        let mut config = FrameConfig {
            gen_flags: cgif::FRAME_GEN_USE_TRANSPARENCY | cgif::FRAME_GEN_USE_DIFF_WINDOW,
            ..FrameConfig::default()
        };
        if has_transparency {
            config.attr_flags |= cgif::FRAME_ATTR_HAS_ALPHA;
            config.trans_index = 0;
        }
        if page > 0 && !has_alpha_constraint {
            let trans = if has_transparency { 0 } else { n_colours as u8 };
            set_transparent(&mut previous_frame, &bytes, &mut index, width, trans);
            if has_transparency {
                config.attr_flags &= !cgif::FRAME_ATTR_HAS_ALPHA;
            }
            config.attr_flags |= cgif::FRAME_ATTR_HAS_SET_TRANS;
            config.trans_index = trans;
        } else {
            previous_frame.copy_from_slice(&bytes);
        }
        if let Some(&d) = delays.get(page) {
            config.delay = (f64::from(d) / 10.0).round_ties_even() as u16;
        }
        if use_local {
            config.attr_flags |= cgif::FRAME_ATTR_USE_LOCAL_TABLE;
            config.local_palette = palette_rgb;
        }
        config.image = index;
        gif.add_frame(config);
    }
    gif.map(Gif::close).ok_or("no frames")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_identical_frames_merge_their_delays() {
        let frame: Vec<u8> = (0..16 * 8)
            .flat_map(|i| [(i * 2) as u8, 100, 200, 255])
            .collect();
        let frames = [frame.clone(), frame].concat();
        let out = gifsave(&frames, 16, 8, &[150, 150], 0, 3).unwrap();
        // One image descriptor, and its delay is 30 (two frames of 15).
        assert!(out.contains(&0x2C));
        let gce = out
            .windows(3)
            .position(|w| w == [0x21, 0xF9, 0x04])
            .unwrap();
        assert_eq!(u16::from_le_bytes([out[gce + 4], out[gce + 5]]), 30);
        assert_eq!(
            out.windows(3).filter(|w| *w == [0x21, 0xF9, 0x04]).count(),
            1
        );
    }
}
