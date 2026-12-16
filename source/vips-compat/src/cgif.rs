//! cgif 0.5.4 (MIT, Copyright (c) 2021-2023 Daniel Löbl: see NOTICE.md) translated to Rust:
//! the frame queue (identical-frame merging, difference window, transparency) and the raw
//! GIF89a writer with its LZW encoder, as libvips 8.18 `cgifsave` drives them.

pub const ATTR_IS_ANIMATED: u32 = 1 << 1;
pub const ATTR_NO_LOOP: u32 = 1 << 4;
pub const FRAME_ATTR_USE_LOCAL_TABLE: u32 = 1 << 0;
pub const FRAME_ATTR_HAS_ALPHA: u32 = 1 << 1;
pub const FRAME_ATTR_HAS_SET_TRANS: u32 = 1 << 2;
pub const FRAME_GEN_USE_TRANSPARENCY: u32 = 1 << 0;
pub const FRAME_GEN_USE_DIFF_WINDOW: u32 = 1 << 1;
const DISPOSAL_LEAVE: u8 = 1 << 2;
const DISPOSAL_BACKGROUND: u8 = 2 << 2;
const MAX_DICT_LEN: u16 = 1 << 12;

#[derive(Clone, Default)]
pub struct FrameConfig {
    pub local_palette: Vec<u8>,
    pub image: Vec<u8>,
    pub attr_flags: u32,
    pub gen_flags: u32,
    pub delay: u16,
    pub trans_index: u8,
}

struct Frame {
    config: FrameConfig,
    disposal: u8,
    trans_index: u8,
}

pub struct Gif {
    width: u16,
    height: u16,
    global_palette: Vec<u8>,
    animated: bool,
    frames: [Option<Frame>; 3],
    head: usize,
    out: Vec<u8>,
}

fn next_power2_ex(n: u16) -> u8 {
    let mut p = 0u8;
    while u32::from(n) > (1u32 << p) {
        p += 1;
    }
    p
}

impl Gif {
    /// `cgif_newgif`: header, global colour table and (unless no-loop) the NETSCAPE block.
    pub fn new(width: u16, height: u16, global_palette: &[u8], attr_flags: u32, loops: u16) -> Gif {
        let mut out = b"GIF89a".to_vec();
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        let size = (global_palette.len() / 3) as u16;
        let pow2 = next_power2_ex(size).max(1);
        out.extend([if size > 0 { 0x80 | (pow2 - 1) } else { 0 }, 0, 0]);
        if size > 0 {
            out.extend(global_palette);
            out.resize(out.len() + ((1usize << pow2) - usize::from(size)) * 3, 0);
        }
        let animated = attr_flags & ATTR_IS_ANIMATED != 0;
        if animated && attr_flags & ATTR_NO_LOOP == 0 {
            out.extend(b"\x21\xFF\x0BNETSCAPE2.0\x03\x01");
            out.extend(loops.to_le_bytes());
            out.push(0);
        }
        Gif {
            width,
            height,
            global_palette: global_palette.to_vec(),
            animated,
            frames: [None, None, None],
            head: 1,
            out,
        }
    }

    fn table<'a>(&'a self, c: &'a FrameConfig) -> &'a [u8] {
        if c.attr_flags & FRAME_ATTR_USE_LOCAL_TABLE != 0 {
            &c.local_palette
        } else {
            &self.global_palette
        }
    }

    /// `cmpPixel`: true when the two indices show the same RGB (or the current one is the
    /// user's transparent index).
    fn same_pixel(&self, cur: &FrameConfig, bef: &FrameConfig, i_cur: u8, i_bef: u8) -> bool {
        if cur.attr_flags & FRAME_ATTR_HAS_SET_TRANS != 0 && i_cur == cur.trans_index {
            return true;
        }
        if bef.attr_flags & FRAME_ATTR_HAS_SET_TRANS != 0 && i_bef == bef.trans_index {
            return false;
        }
        let (tb, tc) = (self.table(bef), self.table(cur));
        let (ib, ic) = (usize::from(i_bef) * 3, usize::from(i_cur) * 3);
        if ib + 3 > tb.len() || ic + 3 > tc.len() {
            return false;
        }
        tb[ib..ib + 3] == tc[ic..ic + 3]
    }

    /// `getDiffArea` / `getDiffAreaGlobalPalette`: (left, top, width, height) of the changed
    /// rectangle, `None` when nothing changed.
    fn diff_area(&self, cur: &FrameConfig, bef: &FrameConfig) -> Option<[u16; 4]> {
        let (w, h) = (usize::from(self.width), usize::from(self.height));
        let plain = cur.attr_flags & (FRAME_ATTR_USE_LOCAL_TABLE | FRAME_ATTR_HAS_SET_TRANS) == 0
            && bef.attr_flags & (FRAME_ATTR_USE_LOCAL_TABLE | FRAME_ATTR_HAS_SET_TRANS) == 0;
        let same = |i: usize| {
            if plain {
                cur.image[i] == bef.image[i]
            } else {
                self.same_pixel(cur, bef, cur.image[i], bef.image[i])
            }
        };
        let row_same = |y: usize| (0..w).all(|x| same(y * w + x));
        let top = (0..h).find(|&y| !row_same(y))?;
        let mut bottom = h - 1;
        while bottom > top && row_same(bottom) {
            bottom -= 1;
        }
        let col_same = |x: usize| (top..=bottom).all(|y| same(y * w + x));
        let left = (0..w).find(|&x| !col_same(x)).unwrap_or(0);
        let mut right = w - 1;
        while col_same(right) {
            right -= 1;
        }
        Some([
            left as u16,
            top as u16,
            (right + 1 - left) as u16,
            (bottom + 1 - top) as u16,
        ])
    }

    /// `flushFrame`.
    fn flush(&mut self, cur_i: usize, bef_i: Option<usize>) {
        let (iw, ih) = (usize::from(self.width), usize::from(self.height));
        let mut cur = self.frames[cur_i].take().expect("queued frame");
        let bef = bef_i.and_then(|i| self.frames[i].as_ref());
        let use_lct = cur.config.attr_flags & FRAME_ATTR_USE_LOCAL_TABLE != 0;
        let has_alpha = cur.config.attr_flags & FRAME_ATTR_HAS_ALPHA != 0;
        let has_set_transp = cur.config.attr_flags & FRAME_ATTR_HAS_SET_TRANS != 0;
        let mut trans_index = cur.trans_index;
        if bef.is_none() || has_alpha {
            cur.config.gen_flags &= !(FRAME_GEN_USE_TRANSPARENCY | FRAME_GEN_USE_DIFF_WINDOW);
        }
        if has_set_transp {
            cur.config.gen_flags &= !FRAME_GEN_USE_TRANSPARENCY;
        }
        let num_entries = (self.table(&cur.config).len() / 3) as u16;
        if num_entries == 256 {
            cur.config.gen_flags &= !FRAME_GEN_USE_TRANSPARENCY;
        }
        let (mut data, [left, top, width, height]) = match bef {
            Some(b) if cur.config.gen_flags & FRAME_GEN_USE_DIFF_WINDOW != 0 => {
                let [l, t, w, h] = self
                    .diff_area(&cur.config, &b.config)
                    .unwrap_or([0, 0, 1, 1]);
                let mut d = Vec::with_capacity(usize::from(w) * usize::from(h));
                for y in 0..usize::from(h) {
                    let start = (y + usize::from(t)) * iw + usize::from(l);
                    d.extend_from_slice(&cur.config.image[start..start + usize::from(w)]);
                }
                (d, [l, t, w, h])
            }
            _ => (cur.config.image.clone(), [0, 0, self.width, self.height]),
        };
        if let Some(b) = bef
            && cur.config.gen_flags & FRAME_GEN_USE_TRANSPARENCY != 0
        {
            let pow2 = next_power2_ex(num_entries).max(2);
            trans_index = ((1u32 << pow2) - 1) as u8;
            if u16::from(trans_index) < num_entries {
                trans_index = ((1u32 << (pow2 + 1)) - 1) as u8;
            }
            for y in 0..usize::from(height) {
                for x in 0..usize::from(width) {
                    let i = y * usize::from(width) + x;
                    let j = (usize::from(top) + y) * iw + usize::from(left) + x;
                    if self.same_pixel(&cur.config, &b.config, data[i], b.config.image[j]) {
                        data[i] = trans_index;
                    }
                }
            }
        }
        let has_trans =
            has_alpha || cur.config.gen_flags & FRAME_GEN_USE_TRANSPARENCY != 0 || has_set_transp;
        let _ = ih;
        let lct = if use_lct {
            Some(cur.config.local_palette.clone())
        } else {
            None
        };
        self.raw_frame(
            &data,
            [left, top, width, height],
            lct.as_deref(),
            has_trans,
            trans_index,
            cur.disposal,
            cur.config.delay,
        );
        self.frames[cur_i] = Some(cur);
    }

    /// `cgif_raw_addframe`.
    #[expect(clippy::too_many_arguments, reason = "mirrors CGIFRaw_FrameConfig")]
    fn raw_frame(
        &mut self,
        data: &[u8],
        [left, top, width, height]: [u16; 4],
        lct: Option<&[u8]>,
        has_trans: bool,
        trans_index: u8,
        disposal: u8,
        delay: u16,
    ) {
        let mut header = vec![b','];
        for v in [left, top, width, height] {
            header.extend(v.to_le_bytes());
        }
        let mut packed = 0u8;
        let mut num_eff = (self.global_palette.len() / 3) as u16;
        let mut pow2_lct = 0;
        if let Some(t) = lct {
            let size = (t.len() / 3) as u16;
            pow2_lct = next_power2_ex(size).max(1);
            packed = 0x80 | (pow2_lct - 1);
            num_eff = size;
        }
        header.push(packed);
        if self.animated && has_trans && u16::from(trans_index) >= num_eff {
            num_eff = u16::from(trans_index) + 1;
        }
        let index = next_power2_ex(num_eff);
        let init_code_len = if index < 3 { 3 } else { index + 1 };
        let init_dict_len = 1u16 << (init_code_len - 1);
        let raster = lzw_stream(data, init_dict_len, init_code_len);
        if self.animated || has_trans {
            let mut flags = disposal;
            let mut t = 0;
            if has_trans {
                flags |= 1;
                t = trans_index;
            }
            self.out.extend([0x21, 0xF9, 0x04, flags]);
            self.out.extend(delay.to_le_bytes());
            self.out.extend([t, 0]);
        }
        self.out.extend(header);
        if let Some(t) = lct {
            self.out.extend(t);
            let left = ((1usize << pow2_lct) - t.len() / 3) * 3;
            self.out.resize(self.out.len() + left, 0);
        }
        self.out.push(init_code_len - 1);
        self.out.extend(raster);
    }

    /// `cgif_addframe`.
    pub fn add_frame(&mut self, config: FrameConfig) {
        let has_set_transp = config.attr_flags & FRAME_ATTR_HAS_SET_TRANS != 0;
        let n = usize::from(self.width) * usize::from(self.height);
        if let Some(head) = &self.frames[self.head] {
            let frame_delay = u32::from(config.delay) + u32::from(head.config.delay);
            if frame_delay <= 0xFFFF {
                let flags = FRAME_ATTR_USE_LOCAL_TABLE | FRAME_ATTR_HAS_SET_TRANS;
                let same = if config.attr_flags & flags == 0 && head.config.attr_flags & flags == 0
                {
                    config.image[..n] == head.config.image[..n]
                } else {
                    (0..n).all(|i| {
                        self.same_pixel(
                            &config,
                            &head.config,
                            config.image[i],
                            head.config.image[i],
                        )
                    })
                };
                if same {
                    if let Some(h) = self.frames[self.head].as_mut() {
                        h.config.delay = frame_delay as u16;
                    }
                    return;
                }
            }
        }
        let mut i = self.head;
        while i < 3 && self.frames[i].is_some() {
            i += 1;
        }
        if i == 3 {
            self.flush(1, Some(0));
            self.frames[0] = self.frames[1].take();
            self.frames[1] = self.frames[2].take();
            i = 2;
        }
        let has_alpha = config.attr_flags & FRAME_ATTR_HAS_ALPHA != 0;
        let trans = config.trans_index;
        self.frames[i] = Some(Frame {
            config,
            disposal: DISPOSAL_LEAVE,
            trans_index: 0,
        });
        self.head = i;
        if has_alpha {
            if let Some(f) = self.frames[i].as_mut() {
                f.trans_index = trans;
            }
            if let Some(prev) = self.frames[i - 1].as_mut() {
                prev.config.gen_flags &= !FRAME_GEN_USE_DIFF_WINDOW;
                prev.disposal = DISPOSAL_BACKGROUND;
            }
        }
        if has_set_transp && let Some(f) = self.frames[i].as_mut() {
            f.trans_index = trans;
        }
    }

    /// `cgif_close`: flush the queue and write the trailer.
    pub fn close(mut self) -> Vec<u8> {
        for i in 1..3 {
            if self.frames[i].is_some() {
                self.flush(i, Some(i - 1).filter(|&j| self.frames[j].is_some()));
            }
        }
        self.out.push(b';');
        self.out
    }
}

/// `LZW_GenerateStream`: LZW codes packed into 255-byte sub-blocks plus the terminator.
fn lzw_stream(data: &[u8], init_dict_len: u16, init_code_len: u8) -> Vec<u8> {
    let codes = lzw_codes(data, init_dict_len);
    let bytes = pack(&codes, init_dict_len, init_code_len);
    let mut out = Vec::with_capacity(bytes.len() + bytes.len() / 255 + 2);
    for block in bytes.chunks(255) {
        out.push(block.len() as u8);
        out.extend(block);
    }
    out.push(0);
    out
}

/// `lzw_generate`: longest-match codes; the dictionary resets (clear code) when full.
fn lzw_codes(data: &[u8], init_dict_len: u16) -> Vec<u16> {
    let mut dict: std::collections::HashMap<(u16, u8), u16> = std::collections::HashMap::new();
    let mut codes = vec![init_dict_len];
    let mut dict_pos = init_dict_len + 2;
    let mut pos = 0;
    while pos < data.len() {
        let mut cur = u16::from(data[pos]);
        while pos + 1 < data.len() {
            match dict.get(&(cur, data[pos + 1])) {
                Some(&next) => {
                    cur = next;
                    pos += 1;
                }
                None => break,
            }
        }
        codes.push(cur);
        if pos + 1 < data.len() {
            if dict_pos < MAX_DICT_LEN {
                dict.insert((cur, data[pos + 1]), dict_pos);
                dict_pos += 1;
            } else {
                codes.push(init_dict_len);
                dict.clear();
                dict_pos = init_dict_len + 2;
            }
        }
        pos += 1;
    }
    codes.push(init_dict_len + 1);
    codes
}

/// `create_byte_list`, bit for bit (including when the code size grows).
fn pack(codes: &[u16], init_dict_len: u16, init_code_len: u8) -> Vec<u8> {
    let mut bytes = vec![0u8];
    let mut n: u32 = 2 * u32::from(init_dict_len);
    let mut bit_offset: u32 = 0;
    let mut code_len = u32::from(init_code_len);
    let mut correct_later = false;
    let mut dict_pos: u32 = 1;
    for &code in codes {
        if code_len < 12 && n - u32::from(init_dict_len) == dict_pos {
            code_len += 1;
            n *= 2;
        }
        correct_later = false;
        let c = u32::from(code);
        *bytes.last_mut().expect("non-empty") |= (c << bit_offset) as u8;
        if code_len + bit_offset >= 8 {
            if code_len + bit_offset == 8 {
                bytes.push(0);
                correct_later = true;
            } else if code_len + bit_offset < 16 {
                bytes.push((c >> (8 - bit_offset)) as u8);
            } else if code_len + bit_offset == 16 {
                bytes.push((c >> (8 - bit_offset)) as u8);
                bytes.push(0);
                correct_later = true;
            } else {
                bytes.push((c >> (8 - bit_offset)) as u8);
                bytes.push((c >> (16 - bit_offset)) as u8);
            }
        }
        bit_offset = (code_len + bit_offset) % 8;
        dict_pos += 1;
        if code == init_dict_len {
            code_len = u32::from(init_code_len);
            n = 2 * u32::from(init_dict_len);
            dict_pos = 1;
        }
    }
    if correct_later {
        bytes.pop();
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_colour_frame_matches_cgif() {
        // 2x2 frame of index 0 with a 2-colour global table, animated, looping.
        let mut g = Gif::new(2, 2, &[0, 0, 0, 255, 255, 255], ATTR_IS_ANIMATED, 0);
        g.add_frame(FrameConfig {
            image: vec![0; 4],
            delay: 10,
            ..FrameConfig::default()
        });
        let out = g.close();
        assert_eq!(&out[..6], b"GIF89a");
        assert_eq!(out[10], 0x80);
        // codes: clear(4) 0 6 0 eoi(5) at 3 bits.
        assert_eq!(&out[out.len() - 6..], &[2, 2, 0x84, 0x51, 0, b';'][..]);
    }
}
