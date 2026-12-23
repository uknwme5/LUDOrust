//! Small software rasterizer used by the game UI.
//!
//! Everything is drawn into an RGBA8 canvas at a logical width of 720 pixels;
//! Android's surface compositor scales the finished frame to the physical
//! screen. Shapes are anti-aliased with signed-distance fields.
//!
//! The inner loops use fixed-point "over" blending on a raw pointer because the
//! UI canvas is opaque nearly everywhere and the hottest paths run 30+ times a
//! second on a phone CPU.

use std::f32::consts::PI;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn hex(value: u32) -> Self {
        Self {
            r: ((value >> 16) & 0xff) as u8,
            g: ((value >> 8) & 0xff) as u8,
            b: (value & 0xff) as u8,
            a: 255,
        }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn mix(self, other: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t + 0.5) as u8;
        Color {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: mix(self.a, other.a),
        }
    }

    pub fn lighten(self, t: f32) -> Color {
        self.mix(Color::rgb(255, 255, 255), t)
    }

    pub fn darken(self, t: f32) -> Color {
        self.mix(Color::rgb(0, 0, 0), t)
    }

    /// Multiply RGB by a factor while keeping alpha.
    pub fn shade(self, factor: f32) -> Color {
        let f = factor.clamp(0.0, 2.0);
        Color {
            r: (self.r as f32 * f).clamp(0.0, 255.0) as u8,
            g: (self.g as f32 * f).clamp(0.0, 255.0) as u8,
            b: (self.b as f32 * f).clamp(0.0, 255.0) as u8,
            a: self.a,
        }
    }
}

#[inline(always)]
fn clamp01(v: f32) -> f32 {
    v.max(0.0).min(1.0)
}

#[inline(always)]
fn smoothstep(x: f32) -> f32 {
    let t = clamp01(x);
    t * t * (3.0 - 2.0 * t)
}

/// `a * b / 255`, rounded, for a, b in 0..=255.
#[inline(always)]
fn mul255(a: u32, b: u32) -> u32 {
    ((a * b + 128) * 257) >> 16
}

/// Signed distance to a rounded rectangle centred at (cx, cy) with half extents
/// (hx, hy) and corner radius r. Negative inside.
#[inline(always)]
fn sd_round_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let r = r.max(0.0).min(hx.min(hy));
    let qx = (px - cx).abs() - hx + r;
    let qy = (py - cy).abs() - hy + r;
    let ax = qx.max(0.0);
    let ay = qy.max(0.0);
    let outer = if ax > 0.0 && ay > 0.0 {
        (ax * ax + ay * ay).sqrt()
    } else {
        ax + ay
    };
    outer + qx.max(qy).min(0.0) - r
}

fn point_in_polygon(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > py) != (yj > py) {
            let x_cross = (xj - xi) * (py - yi) / (yj - yi) + xi;
            if px < x_cross {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Falloff table for soft shadows: 0 = fully inside, 255 = no coverage.
fn shadow_lut() -> &'static [u8; 256] {
    static LUT: OnceLock<[u8; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0u8; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let x = i as f32 / 255.0;
            let fall = 1.0 - smoothstep(x);
            *slot = (fall * 255.0 + 0.5) as u8;
        }
        table
    })
}

/// Blend a source colour with *integer* alpha (0..=255) at `p[idx..idx+4]`.
///
/// `p` must point at a pixel inside the canvas. When the destination pixel is
/// opaque (the common case) the mix is done entirely in fixed point.
///
/// # Safety
/// `idx + 3` must be within the pixel buffer.
#[inline(always)]
unsafe fn blend_a_raw(p: *mut u8, idx: usize, color: Color, a: u32) {
    if a == 0 {
        return;
    }
    let dst = p.add(idx);
    let da = *dst.add(3) as u32;
    if da == 255 {
        if a >= 255 {
            *dst = color.r;
            *dst.add(1) = color.g;
            *dst.add(2) = color.b;
        } else {
            let ia = 255 - a;
            let r = color.r as u32 * a + *dst as u32 * ia;
            let g = color.g as u32 * a + *dst.add(1) as u32 * ia;
            let b = color.b as u32 * a + *dst.add(2) as u32 * ia;
            *dst = (((r + 128) * 257) >> 16) as u8;
            *dst.add(1) = (((g + 128) * 257) >> 16) as u8;
            *dst.add(2) = (((b + 128) * 257) >> 16) as u8;
        }
        return;
    }
    // Non-opaque destination (only happens while building cached layers).
    if da == 0 {
        *dst = color.r;
        *dst.add(1) = color.g;
        *dst.add(2) = color.b;
        *dst.add(3) = a as u8;
        return;
    }
    let sa = a as f32 / 255.0;
    let daf = da as f32 / 255.0;
    let inv = 1.0 - sa;
    let dw = daf * inv;
    let out_a = sa + dw;
    *dst = ((color.r as f32 * sa + *dst as f32 * dw) / out_a + 0.5) as u8;
    *dst.add(1) = ((color.g as f32 * sa + *dst.add(1) as f32 * dw) / out_a + 0.5) as u8;
    *dst.add(2) = ((color.b as f32 * sa + *dst.add(2) as f32 * dw) / out_a + 0.5) as u8;
    *dst.add(3) = (out_a * 255.0 + 0.5) as u8;
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    /// RGBA8, row-major, not premultiplied.
    pub pixels: Vec<u8>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            pixels: vec![0; w * h * 4],
        }
    }

    pub fn filled(w: usize, h: usize, color: Color) -> Self {
        let mut c = Self::new(w, h);
        for px in c.pixels.chunks_exact_mut(4) {
            px[0] = color.r;
            px[1] = color.g;
            px[2] = color.b;
            px[3] = color.a;
        }
        c
    }

    pub fn copy_from(&mut self, other: &Canvas) {
        assert_eq!(self.w, other.w);
        assert_eq!(self.h, other.h);
        self.pixels.copy_from_slice(&other.pixels);
    }

    #[inline]
    pub fn blend_at(&mut self, x: i32, y: i32, color: Color, alpha: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        if alpha <= 0.0 || color.a == 0 {
            return;
        }
        let a = (alpha.min(1.0) * color.a as f32 + 0.5) as u32;
        if a == 0 {
            return;
        }
        let idx = ((y as usize) * self.w + x as usize) * 4;
        unsafe { blend_a_raw(self.pixels.as_mut_ptr(), idx, color, a) };
    }

    /// Blend one pixel at offset `idx` with coverage `cov` (0..=1).
    #[inline(always)]
    fn blend_idx(&mut self, idx: usize, color: Color, cov: f32) {
        if cov <= 0.0 || color.a == 0 {
            return;
        }
        let a = (cov.min(1.0) * color.a as f32 + 0.5) as u32;
        if a == 0 {
            return;
        }
        unsafe { blend_a_raw(self.pixels.as_mut_ptr(), idx, color, a) };
    }

    /// Blend one pixel at offset `idx` with a pre-multiplied integer alpha.
    #[inline(always)]
    fn blend_idx_a(&mut self, idx: usize, color: Color, a: u32) {
        if a == 0 {
            return;
        }
        unsafe { blend_a_raw(self.pixels.as_mut_ptr(), idx, color, a) };
    }

    /// Blend a translucent colour over the whole canvas (used for modal scrims).
    pub fn overlay(&mut self, color: Color) {
        let a = color.a as u32;
        if a == 0 {
            return;
        }
        let n = self.w * self.h;
        let p = self.pixels.as_mut_ptr();
        let ia = 255 - a;
        let (sr, sg, sb) = (color.r as u32, color.g as u32, color.b as u32);
        // Fast path only valid when the whole canvas is opaque (it is, for the
        // frame buffer); fall back per-pixel otherwise.
        for i in 0..n {
            let idx = i * 4;
            unsafe {
                if *p.add(idx + 3) == 255 {
                    if a >= 255 {
                        *p.add(idx) = color.r;
                        *p.add(idx + 1) = color.g;
                        *p.add(idx + 2) = color.b;
                    } else {
                        let r = sr * a + *p.add(idx) as u32 * ia;
                        let g = sg * a + *p.add(idx + 1) as u32 * ia;
                        let b = sb * a + *p.add(idx + 2) as u32 * ia;
                        *p.add(idx) = (((r + 128) * 257) >> 16) as u8;
                        *p.add(idx + 1) = (((g + 128) * 257) >> 16) as u8;
                        *p.add(idx + 2) = (((b + 128) * 257) >> 16) as u8;
                    }
                } else {
                    blend_a_raw(p, idx, color, a);
                }
            }
        }
    }

    /// Blend a source canvas on top of this one at (ox, oy).
    pub fn blit(&mut self, src: &Canvas, ox: i32, oy: i32, opacity: f32) {
        if opacity <= 0.0 {
            return;
        }
        let x0 = ox.max(0);
        let y0 = oy.max(0);
        let x1 = (ox + src.w as i32).min(self.w as i32);
        let y1 = (oy + src.h as i32).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let sw = src.w;
        let op_a = (opacity.min(1.0) * 255.0 + 0.5) as u32;
        let count = (x1 - x0) as usize;
        let sx0 = (x0 - ox) as usize;
        let dx0 = x0 as usize;
        let full_opacity = op_a >= 255;
        let dst_ptr = self.pixels.as_mut_ptr();
        let src_ptr = src.pixels.as_ptr();
        for y in y0..y1 {
            let sy = (y - oy) as usize;
            let sbase = (sy * sw + sx0) * 4;
            let dbase = (y as usize * self.w + dx0) * 4;
            for i in 0..count {
                let si = sbase + i * 4;
                let di = dbase + i * 4;
                unsafe {
                    let sa = *src_ptr.add(si + 3) as u32;
                    if sa == 0 {
                        continue;
                    }
                    let a = if full_opacity { sa } else { mul255(sa, op_a) };
                    if a == 0 {
                        continue;
                    }
                    let color = Color::rgb(*src_ptr.add(si), *src_ptr.add(si + 1), *src_ptr.add(si + 2));
                    if a == 255 && *dst_ptr.add(di + 3) == 255 {
                        *dst_ptr.add(di) = color.r;
                        *dst_ptr.add(di + 1) = color.g;
                        *dst_ptr.add(di + 2) = color.b;
                    } else {
                        blend_a_raw(dst_ptr, di, color, a);
                    }
                }
            }
        }
    }

    /// Fast path for opaque full-canvas copies.
    pub fn copy_from_opaque(&mut self, other: &Canvas) {
        assert_eq!(self.w, other.w);
        assert_eq!(self.h, other.h);
        self.pixels.copy_from_slice(&other.pixels);
    }

    /// Tint an 8-bit alpha bitmap with `color` and blend at (x, y).
    #[allow(clippy::too_many_arguments)]
    pub fn blend_alpha_bitmap(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        alphas: &[u8],
        color: Color,
        alpha: f32,
    ) {
        let w_us = w as usize;
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let eff = alpha.min(1.0) * (color.a as f32 / 255.0);
        if eff <= 0.0 {
            return;
        }
        let dst = self.pixels.as_mut_ptr();
        for py in y0..y1 {
            let sy = (py - y) as usize;
            let row = &alphas[sy * w_us..(sy + 1) * w_us];
            let mut di = (py as usize * self.w + x0 as usize) * 4;
            for px in x0..x1 {
                let a8 = row[(px - x) as usize] as u32;
                if a8 != 0 {
                    let a = (a8 as f32 * eff + 0.5) as u32;
                    if a != 0 {
                        unsafe { blend_a_raw(dst, di, color, a) };
                    }
                }
                di += 4;
            }
        }
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || color.a == 0 || self.w == 0 || self.h == 0 {
            return;
        }
        let x0 = (x.floor() as i32 - 1).max(0);
        let y0 = (y.floor() as i32 - 1).max(0);
        let x1 = ((x + w).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((y + h).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for py in y0..y1 {
            let cy = py as f32 + 0.5;
            let cov_y = clamp01(cy - y + 0.5).min(clamp01(y + h - cy + 0.5));
            if cov_y <= 0.0 {
                continue;
            }
            let mut idx = (py as usize * self.w + x0 as usize) * 4;
            for px in x0..x1 {
                let cx = px as f32 + 0.5;
                let cov = clamp01(cx - x + 0.5).min(clamp01(x + w - cx + 0.5)) * cov_y;
                if cov > 0.0 {
                    self.blend_idx(idx, color, cov);
                }
                idx += 4;
            }
        }
    }

    pub fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || color.a == 0 {
            return;
        }
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.clamp(0.0, hx.min(hy));
        let x0 = (x.floor() as i32 - 1).max(0);
        let y0 = (y.floor() as i32 - 1).max(0);
        let x1 = ((x + w).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((y + h).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let d = sd_round_rect(fx, fy, cx, cy, hx, hy, r);
                let cov = clamp01(0.5 - d);
                if cov > 0.0 {
                    self.blend_idx(idx, color, cov);
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_round_rect_gradient(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        top: Color,
        bottom: Color,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.clamp(0.0, hx.min(hy));
        let x0 = (x.floor() as i32 - 1).max(0);
        let y0 = (y.floor() as i32 - 1).max(0);
        let x1 = ((x + w).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((y + h).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            let t = clamp01((fy - y) / h);
            let col = Color {
                r: (top.r as f32 + (bottom.r as f32 - top.r as f32) * t + 0.5) as u8,
                g: (top.g as f32 + (bottom.g as f32 - top.g as f32) * t + 0.5) as u8,
                b: (top.b as f32 + (bottom.b as f32 - top.b as f32) * t + 0.5) as u8,
                a: (top.a as f32 + (bottom.a as f32 - top.a as f32) * t + 0.5) as u8,
            };
            let ca = col.a as f32;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let d = sd_round_rect(fx, fy, cx, cy, hx, hy, r);
                if d < 0.5 {
                    let cov = clamp01(0.5 - d);
                    let a = (cov * ca + 0.5) as u32;
                    if a != 0 {
                        self.blend_idx_a(idx, col, a);
                    }
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    /// Strokes the inside edge of the given rounded rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn stroke_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, width: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || width <= 0.0 || color.a == 0 {
            return;
        }
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hw = width * 0.5;
        let chx = (w * 0.5 - hw).max(0.0);
        let chy = (h * 0.5 - hw).max(0.0);
        let cr = (radius - hw).max(0.0).min(chx.min(chy));
        let x0 = (x.floor() as i32 - 2).max(0);
        let y0 = (y.floor() as i32 - 2).max(0);
        let x1 = ((x + w).ceil() as i32 + 2).min(self.w as i32);
        let y1 = ((y + h).ceil() as i32 + 2).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let band = hw + 1.0;
        // Horizontal span of the straight edges and the vertical band where the
        // centre-line distance can fall inside the stroke.
        let ix0 = cx - chx;
        let ix1 = cx + chx;
        let iy0 = cy - chy;
        let iy1 = cy + chy;
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            // Rows far above/below the straight edges only have pixels near the
            // rounded corners: the cheap bounding test inside sd handles those.
            let in_hband = fy > iy0 - band && fy < iy1 + band;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                if in_hband || (fx > ix0 - cr - band && fx < ix1 + cr + band) {
                    let center_d = sd_round_rect(fx, fy, cx, cy, chx, chy, cr);
                    let d = center_d.abs() - hw;
                    if d < 0.5 {
                        let cov = clamp01(0.5 - d);
                        self.blend_idx(idx, color, cov);
                    }
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    /// Soft falloff shadow for a rounded rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn shadow_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, blur: f32, color: Color) {
        if w <= 0.0 || h <= 0.0 || blur <= 0.0 || color.a == 0 {
            return;
        }
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.clamp(0.0, hx.min(hy));
        let x0 = (x - blur).floor().max(0.0) as i32;
        let y0 = (y - blur).floor().max(0.0) as i32;
        let x1 = ((x + w + blur).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((y + h + blur).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let lut = shadow_lut();
        let span = blur * 1.25;
        let inv_span = 1.0 / span;
        let start = -blur * 0.25;
        let ca = color.a as u32;
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let fy = py as f32 + 0.5;
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let d = sd_round_rect(fx, fy, cx, cy, hx, hy, r);
                let s = d - start;
                if s < span {
                    let a = if s <= 0.0 {
                        ca
                    } else {
                        let k = (s * inv_span * 255.0) as usize;
                        mul255(lut[k.min(255)] as u32, ca)
                    };
                    if a != 0 {
                        self.blend_idx_a(idx, color, a);
                    }
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        if r <= 0.0 || color.a == 0 {
            return;
        }
        let x0 = ((cx - r).floor() as i32 - 1).max(0);
        let y0 = ((cy - r).floor() as i32 - 1).max(0);
        let x1 = ((cx + r).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((cy + r).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let d = dist - r;
                if d < 0.5 {
                    let cov = clamp01(0.5 - d);
                    self.blend_idx(idx, color, cov);
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    /// Circle filled with a radial gradient from `inner` near the focus point to
    /// `outer` at the rim.
    #[allow(clippy::too_many_arguments)]
    pub fn fill_circle_radial(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        inner: Color,
        outer: Color,
        focus_dx: f32,
        focus_dy: f32,
    ) {
        if r <= 0.0 {
            return;
        }
        let fx = cx + focus_dx;
        let fy = cy + focus_dy;
        let max_dist = r + focus_dx.hypot(focus_dy);
        let inv_dist = if max_dist > 0.0 { 1.0 / max_dist } else { 0.0 };
        let x0 = ((cx - r).floor() as i32 - 1).max(0);
        let y0 = ((cy - r).floor() as i32 - 1).max(0);
        let x1 = ((cx + r).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((cy + r).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let pyc = py as f32 + 0.5;
            let dy = pyc - cy;
            for px in x0..x1 {
                let pxc = px as f32 + 0.5;
                let dx = pxc - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let d = dist - r;
                if d < 0.5 {
                    let cov = clamp01(0.5 - d);
                    let fdx = pxc - fx;
                    let fdy = pyc - fy;
                    let t = smoothstep((fdx * fdx + fdy * fdy).sqrt() * inv_dist);
                    let col = Color {
                        r: (inner.r as f32 + (outer.r as f32 - inner.r as f32) * t + 0.5) as u8,
                        g: (inner.g as f32 + (outer.g as f32 - inner.g as f32) * t + 0.5) as u8,
                        b: (inner.b as f32 + (outer.b as f32 - inner.b as f32) * t + 0.5) as u8,
                        a: 255,
                    };
                    self.blend_idx(idx, col, cov);
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, r: f32, width: f32, color: Color) {
        if r <= 0.0 || width <= 0.0 || color.a == 0 {
            return;
        }
        let outer = r + width * 0.5;
        let x0 = ((cx - outer).floor() as i32 - 1).max(0);
        let y0 = ((cy - outer).floor() as i32 - 1).max(0);
        let x1 = ((cx + outer).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((cy + outer).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let half = width * 0.5;
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let d = (dist - r).abs() - half;
                if d < 0.5 {
                    let cov = clamp01(0.5 - d);
                    self.blend_idx(idx, color, cov);
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    pub fn fill_ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, color: Color) {
        if rx <= 0.0 || ry <= 0.0 || color.a == 0 {
            return;
        }
        let x0 = ((cx - rx).floor() as i32 - 1).max(0);
        let y0 = ((cy - ry).floor() as i32 - 1).max(0);
        let x1 = ((cx + rx).ceil() as i32 + 1).min(self.w as i32);
        let y1 = ((cy + ry).ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let scale = rx.min(ry);
        let inv_rx = 1.0 / rx;
        let inv_ry = 1.0 / ry;
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let ny = (py as f32 + 0.5 - cy) * inv_ry;
            for px in x0..x1 {
                let nx = (px as f32 + 0.5 - cx) * inv_rx;
                let k = (nx * nx + ny * ny).sqrt();
                let d = (k - 1.0) * scale;
                if d < 0.5 {
                    let cov = clamp01(0.5 - d);
                    self.blend_idx(idx, color, cov);
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        if width <= 0.0 || color.a == 0 {
            return;
        }
        let half = width * 0.5;
        let min_x = ((x1.min(x2) - half).floor() as i32 - 1).max(0);
        let min_y = ((y1.min(y2) - half).floor() as i32 - 1).max(0);
        let max_x = ((x1.max(x2) + half).ceil() as i32 + 1).min(self.w as i32);
        let max_y = ((y1.max(y2) + half).ceil() as i32 + 1).min(self.h as i32);
        if min_x >= max_x || min_y >= max_y {
            return;
        }
        let vx = x2 - x1;
        let vy = y2 - y1;
        let inv_len2 = 1.0 / (vx * vx + vy * vy).max(1e-6);
        let count = (max_x - min_x) as usize;
        let mut idx = (min_y as usize * self.w + min_x as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in min_y..max_y {
            let fy = py as f32 + 0.5;
            for px in min_x..max_x {
                let fx = px as f32 + 0.5;
                let t = clamp01(((fx - x1) * vx + (fy - y1) * vy) * inv_len2);
                let qx = fx - (x1 + vx * t);
                let qy = fy - (y1 + vy * t);
                let d = (qx * qx + qy * qy).sqrt() - half;
                if d < 0.5 {
                    let cov = clamp01(0.5 - d);
                    self.blend_idx(idx, color, cov);
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    pub fn fill_polygon(&mut self, points: &[(f32, f32)], color: Color) {
        if points.len() < 3 || color.a == 0 {
            return;
        }
        let (mut min_x, mut min_y, mut max_x, mut max_y) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for &(x, y) in points {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
        let x0 = (min_x.floor() as i32 - 1).max(0);
        let y0 = (min_y.floor() as i32 - 1).max(0);
        let x1 = (max_x.ceil() as i32 + 1).min(self.w as i32);
        let y1 = (max_y.ceil() as i32 + 1).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        // 4x4 supersampling is cheap for the small star/triangle shapes we draw.
        const SS: i32 = 4;
        let inv = 1.0 / (SS * SS) as f32;
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            for px in x0..x1 {
                let mut hits = 0;
                for sy in 0..SS {
                    let fy = py as f32 + (sy as f32 + 0.5) / SS as f32;
                    for sx in 0..SS {
                        let fx = px as f32 + (sx as f32 + 0.5) / SS as f32;
                        if point_in_polygon(fx, fy, points) {
                            hits += 1;
                        }
                    }
                }
                if hits > 0 {
                    self.blend_idx(idx, color, hits as f32 * inv);
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }

    pub fn fill_star(&mut self, cx: f32, cy: f32, outer: f32, inner: f32, rotation: f32, color: Color) {
        let mut pts = [(0.0_f32, 0.0_f32); 10];
        for (i, p) in pts.iter_mut().enumerate() {
            let angle = rotation - PI * 0.5 + i as f32 * PI / 5.0;
            let r = if i % 2 == 0 { outer } else { inner };
            *p = (cx + angle.cos() * r, cy + angle.sin() * r);
        }
        self.fill_polygon(&pts, color);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_round_rect_rot(
        &mut self,
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        radius: f32,
        angle: f32,
        color: Color,
    ) {
        if w <= 0.0 || h <= 0.0 || color.a == 0 {
            return;
        }
        let (sn, cs) = angle.sin_cos();
        let bound = (w.hypot(h)) * 0.5 + 2.0;
        let x0 = ((cx - bound).floor() as i32).max(0);
        let y0 = ((cy - bound).floor() as i32).max(0);
        let x1 = ((cx + bound).ceil() as i32).min(self.w as i32);
        let y1 = ((cy + bound).ceil() as i32).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.clamp(0.0, hx.min(hy));
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - cy;
            let mut idx = (py as usize * self.w + x0 as usize) * 4;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - cx;
                // Inverse rotation into the shape's local frame.
                let lx = dx * cs + dy * sn;
                let ly = -dx * sn + dy * cs;
                let d = sd_round_rect(lx, ly, 0.0, 0.0, hx, hy, r);
                if d < 0.5 {
                    let cov = clamp01(0.5 - d);
                    self.blend_idx(idx, color, cov);
                }
                idx += 4;
            }
        }
    }

    /// Add a soft radial glow (used for backgrounds and highlights).
    #[allow(clippy::too_many_arguments)]
    pub fn radial_glow(&mut self, cx: f32, cy: f32, radius: f32, color: Color, strength: f32) {
        if radius <= 0.0 || strength <= 0.0 || color.a == 0 {
            return;
        }
        let x0 = ((cx - radius).floor() as i32).max(0);
        let y0 = ((cy - radius).floor() as i32).max(0);
        let x1 = ((cx + radius).ceil() as i32).min(self.w as i32);
        let y1 = ((cy + radius).ceil() as i32).min(self.h as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let inv = 1.0 / radius;
        let k = strength.min(1.0) * color.a as f32;
        let count = (x1 - x0) as usize;
        let mut idx = (y0 as usize * self.w + x0 as usize) * 4;
        let row_skip = (self.w - count) * 4;
        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy) * inv;
            let dy2 = dy * dy;
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx) * inv;
                let d2 = dx * dx + dy2;
                if d2 < 1.0 {
                    let f = 1.0 - d2;
                    let a = (f * f * k + 0.5) as u32;
                    if a != 0 {
                        self.blend_idx_a(idx, color, a);
                    }
                }
                idx += 4;
            }
            idx += row_skip;
        }
    }
}
