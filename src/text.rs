//! Text layout and drawing on top of the pre-rendered glyph atlas.

use crate::render::{Canvas, Color};
use crate::text_atlas::{Glyph, ATLAS, BODY, H1, H2, HERO, SMALL, STYLES, TITLE};

pub use crate::text_atlas::{BODY as STYLE_BODY, H1 as STYLE_H1, H2 as STYLE_H2, HERO as STYLE_HERO, SMALL as STYLE_SMALL, TITLE as STYLE_TITLE};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct InkBox {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

fn style_glyphs(style: usize) -> &'static [Glyph] {
    STYLES[style].glyphs
}

fn glyph(style: usize, code: u32) -> Option<&'static Glyph> {
    style_glyphs(style)
        .binary_search_by_key(&code, |g| g.code)
        .ok()
        .map(|i| &style_glyphs(style)[i])
}

/// Ink bounds relative to the pen origin on the style's line top.
pub fn ink_box(style: usize, text: &str, tracking: f32) -> InkBox {
    let mut pen = 0.0_f32;
    let mut first = true;
    let mut b = InkBox::default();
    for ch in text.chars() {
        let code = ch as u32;
        let g = glyph(style, code).or_else(|| glyph(style, '?' as u32));
        if let Some(g) = g {
            if g.w > 0 && g.h > 0 {
                let x0 = pen + g.xoff as f32;
                let x1 = x0 + g.w as f32;
                let y0 = g.yoff as f32;
                let y1 = y0 + g.h as f32;
                if first {
                    b.min_x = x0;
                    b.max_x = x1;
                    b.min_y = y0;
                    b.max_y = y1;
                    first = false;
                } else {
                    b.min_x = b.min_x.min(x0);
                    b.max_x = b.max_x.max(x1);
                    b.min_y = b.min_y.min(y0);
                    b.max_y = b.max_y.max(y1);
                }
            }
            pen += g.advance + tracking;
        }
    }
    if first {
        InkBox::default()
    } else {
        b
    }
}

/// Visible width of `text` (ignores tracking after the final glyph).
pub fn text_width(style: usize, text: &str, tracking: f32) -> f32 {
    let b = ink_box(style, text, tracking);
    (b.max_x - b.min_x).max(0.0)
}

/// Draw `text` with its ink box vertically centred on `cy`.
///
/// * `Align::Left` places the left edge of the ink at `x`.
/// * `Align::Center` centres the ink horizontally on `x`.
/// * `Align::Right` places the right edge of the ink at `x`.
#[allow(clippy::too_many_arguments)]
pub fn draw_text(
    canvas: &mut Canvas,
    style: usize,
    x: f32,
    cy: f32,
    align: Align,
    tracking: f32,
    text: &str,
    color: Color,
    alpha: f32,
) -> f32 {
    if text.is_empty() || alpha <= 0.0 {
        return 0.0;
    }
    let b = ink_box(style, text, tracking);
    let origin_x = match align {
        Align::Left => x - b.min_x,
        Align::Center => x - (b.min_x + b.max_x) * 0.5,
        Align::Right => x - b.max_x,
    };
    let origin_y = cy - (b.min_y + b.max_y) * 0.5;

    let mut pen = origin_x;
    for ch in text.chars() {
        let code = ch as u32;
        let g = match glyph(style, code).or_else(|| glyph(style, '?' as u32)) {
            Some(g) => g,
            None => continue,
        };
        if g.w > 0 && g.h > 0 {
            let gx = (pen + g.xoff as f32).round() as i32;
            let gy = (origin_y + g.yoff as f32).round() as i32;
            let w = g.w as i32;
            let h = g.h as i32;
            let start = g.offset as usize;
            canvas.blend_alpha_bitmap(gx, gy, w, h, &ATLAS[start..start + (g.w as usize * g.h as usize)], color, alpha);
        }
        pen += g.advance + tracking;
    }
    b.max_x - b.min_x
}

/// Draw text with a soft dark drop shadow, useful for titles over the background.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_shadow(
    canvas: &mut Canvas,
    style: usize,
    x: f32,
    cy: f32,
    align: Align,
    tracking: f32,
    text: &str,
    color: Color,
    alpha: f32,
    shadow: Color,
    offset_y: f32,
) -> f32 {
    draw_text(canvas, style, x, cy + offset_y, align, tracking, text, shadow, alpha * 0.55);
    draw_text(canvas, style, x, cy, align, tracking, text, color, alpha)
}

/// A convenience alias table so callers can use readable style constants.
pub const TITLE_STYLE: usize = TITLE;
pub const HERO_STYLE: usize = HERO;
pub const H1_STYLE: usize = H1;
pub const H2_STYLE: usize = H2;
pub const BODY_STYLE: usize = BODY;
pub const SMALL_STYLE: usize = SMALL;
