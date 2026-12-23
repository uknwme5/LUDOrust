//! Layout and rendering for the menu, board, HUD, animations and overlays.

use std::f32::consts::{PI, TAU};

use crate::ai::Difficulty;
use crate::app::{
    App, CpuMode, GameMode, Hit, PassMode, Phase, Screen, SettleReason, Toast, DEFAULT_SAFE_BOTTOM,
    LOGICAL_WIDTH,
};
use crate::game::{
    Game, FINISH, HOME_COLUMNS, START_CELLS, TRACK, YARD_ORIGINS, YARD_SLOTS,
};
use crate::render::{Canvas, Color};
use crate::rng::Rng;
use crate::text::{self, Align};
use crate::text_atlas::{BODY, H1, H2, HERO, SMALL, TITLE};
use crate::theme::*;

// ---------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }

    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn inset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w - dx * 2.0, self.h - dy * 2.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MenuLayout {
    pub mute: Rect,
    pub eyebrow_y: f32,
    pub tiles_y: f32,
    pub tile_size: f32,
    pub tile_gap: f32,
    pub pill: Rect,
    pub tagline_y: f32,
    pub rules: Rect,
    pub tabs: Rect,
    pub format_label_y: f32,
    pub format: Rect,
    pub desc_y: f32,
    pub level_label_y: f32,
    pub level: Rect,
    pub fast_dice: Rect,
    pub start: Rect,
    pub tip_y: f32,
    pub footer_y: f32,
}

impl MenuLayout {
    pub fn tile_x(&self, index: usize) -> f32 {
        let total = 4.0 * self.tile_size + 3.0 * self.tile_gap;
        (LOGICAL_WIDTH - total) * 0.5 + index as f32 * (self.tile_size + self.tile_gap)
    }

    /// Touch target for the `VS CPU` (0) or `PASS & PLAY` (1) tab.
    pub fn tab(&self, index: usize) -> Rect {
        let w = self.tabs.w * 0.5;
        Rect::new(self.tabs.x + index as f32 * w, self.tabs.y, w, self.tabs.h)
    }

    /// Touch target for one segment of the match-format picker.
    pub fn format_seg(&self, index: usize, count: usize) -> Rect {
        let w = self.format.w / count.max(1) as f32;
        Rect::new(self.format.x + index as f32 * w, self.format.y, w, self.format.h)
    }

    /// Touch target for a CPU difficulty segment.
    pub fn level_seg(&self, index: usize) -> Rect {
        let w = self.level.w / 3.0;
        Rect::new(self.level.x + index as f32 * w, self.level.y, w, self.level.h)
    }
}

pub fn menu_layout(h: f32, safe_bottom: f32, safe_top: f32) -> MenuLayout {
    let extra = (h - safe_bottom - safe_top - 1204.0).max(0.0);
    let top = safe_top + 38.0 + extra * 0.08;
    let mute = Rect::new(LOGICAL_WIDTH - 24.0 - 56.0, safe_top + 22.0 + extra * 0.02, 56.0, 56.0);
    let eyebrow_y = top + 10.0;
    let tile_size = 108.0;
    let tile_gap = 14.0;
    let tiles_y = top + 36.0 + extra * 0.03;
    let pill_y = tiles_y + tile_size + 22.0 + extra * 0.015;
    let pill = Rect::new(LOGICAL_WIDTH * 0.5 - 142.0, pill_y, 284.0, 48.0);
    let tagline_y = pill.bottom() + 26.0 + extra * 0.015;

    let footer_y = h - safe_bottom - 18.0;
    let tip_y = footer_y - 36.0;
    let start_h = 88.0;
    let start_y = tip_y - 34.0 - start_h - extra * 0.14;
    let start = Rect::new(36.0, start_y, 648.0, start_h);

    let fast_h = 54.0;
    let fast_y = start.y - 20.0 - fast_h;
    let fast_dice = Rect::new(72.0, fast_y, 576.0, fast_h);

    let level_h = 62.0;
    let level_y = fast_dice.y - 22.0 - level_h;
    let level = Rect::new(56.0, level_y, 608.0, level_h);
    let level_label_y = level.y - 22.0;

    let desc_y = level_label_y - 34.0;
    let format_h = 64.0;
    let format_y = desc_y - 26.0 - format_h;
    let format = Rect::new(36.0, format_y, 648.0, format_h);
    let format_label_y = format.y - 22.0;

    let tabs_h = 64.0;
    let tabs_y = format_label_y - 22.0 - tabs_h;
    let tabs = Rect::new(36.0, tabs_y, 648.0, tabs_h);

    let rules_h = 112.0;
    let rules_y = ((tagline_y + 18.0) + tabs.y) * 0.5 - rules_h * 0.5;
    let rules = Rect::new(36.0, rules_y, 648.0, rules_h);

    MenuLayout {
        mute,
        eyebrow_y,
        tiles_y,
        tile_size,
        tile_gap,
        pill,
        tagline_y,
        rules,
        tabs,
        format_label_y,
        format,
        desc_y,
        level_label_y,
        level,
        fast_dice,
        start,
        tip_y,
        footer_y,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GameLayout {
    pub header_y: f32,
    pub header_menu: Rect,
    pub cards_y: f32,
    pub card_xs: [f32; 4],
    pub card_w: f32,
    pub card_h: f32,
    pub board: Rect,
    pub controls: Rect,
    pub tip_y: f32,
    pub footer_y: f32,
}

impl GameLayout {
    pub fn card(&self, index: usize) -> Rect {
        Rect::new(self.card_xs[index], self.cards_y, self.card_w, self.card_h)
    }

    pub fn grid_origin(&self) -> (f32, f32) {
        (self.board.x + 10.0, self.board.y + 10.0)
    }

    pub fn cell(&self) -> f32 {
        668.0 / 15.0
    }

    pub fn grid_to_screen(&self, gx: f32, gy: f32) -> (f32, f32) {
        let (ox, oy) = self.grid_origin();
        let cell = self.cell();
        (ox + gx * cell, oy + gy * cell)
    }
}

pub fn game_layout(h: f32, safe_bottom: f32, safe_top: f32) -> GameLayout {
    let extra = (h - safe_bottom - safe_top - 1204.0).max(0.0);
    let header_y = safe_top + 28.0 + extra * 0.10;
    let header_menu = Rect::new(LOGICAL_WIDTH - 20.0 - 108.0, header_y, 108.0, 46.0);
    let cards_y = header_y + 56.0 + extra * 0.03;
    let card_h = 84.0;
    let card_w = (LOGICAL_WIDTH - 32.0 - 30.0) / 4.0;
    let card_xs = [
        16.0,
        16.0 + (card_w + 10.0),
        16.0 + (card_w + 10.0) * 2.0,
        16.0 + (card_w + 10.0) * 3.0,
    ];
    let board_y = cards_y + card_h + 18.0 + extra * 0.04;
    let board = Rect::new(16.0, board_y, 688.0, 688.0);

    let controls_h = 204.0;
    let footer_y = h - safe_bottom - 16.0;
    let tip_y = footer_y - 30.0;
    let avail = (tip_y - 12.0 - controls_h - board.bottom()).max(16.0);
    let gap = 14.0 + (avail - 14.0) * 0.48;
    let controls = Rect::new(16.0, board.bottom() + gap.max(12.0), 688.0, controls_h);

    GameLayout {
        header_y,
        header_menu,
        cards_y,
        card_xs,
        card_w,
        card_h,
        board,
        controls,
        tip_y,
        footer_y,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PauseLayout {
    pub card: Rect,
    pub resume: Rect,
    pub restart: Rect,
    pub mute: Rect,
    pub fast_dice: Rect,
    pub quit: Rect,
}

pub fn pause_layout(h: f32) -> PauseLayout {
    let card = Rect::new(80.0, (h - 506.0) * 0.46, 560.0, 506.0);
    let row_w = card.w - 80.0;
    let half_gap = 12.0;
    let half_w = (row_w - half_gap) * 0.5;
    PauseLayout {
        card,
        resume: Rect::new(card.x + 40.0, card.y + 180.0, row_w, 74.0),
        restart: Rect::new(card.x + 40.0, card.y + 268.0, row_w, 70.0),
        mute: Rect::new(card.x + 40.0, card.y + 354.0, half_w, 62.0),
        fast_dice: Rect::new(card.x + 40.0 + half_w + half_gap, card.y + 354.0, half_w, 62.0),
        quit: Rect::new(card.x + 40.0, card.y + 432.0, row_w, 52.0),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GameOverLayout {
    pub card: Rect,
    pub primary: Rect,
    pub secondary: Rect,
}

pub fn game_over_layout(h: f32) -> GameOverLayout {
    let card = Rect::new(64.0, (h - 500.0) * 0.46, 592.0, 500.0);
    GameOverLayout {
        card,
        primary: Rect::new(card.x + 40.0, card.y + 300.0, 512.0, 80.0),
        secondary: Rect::new(card.x + 40.0, card.y + 394.0, 512.0, 68.0),
    }
}

// ---------------------------------------------------------------------------
// Renderer / caches
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum OverlayKey {
    Pause,
    GameOver(u64),
}

pub struct UiRenderer {
    pub w: usize,
    pub h: usize,
    safe_top: i32,
    safe_bottom: i32,
    bg_menu: Canvas,
    bg_game: Canvas,
    board: Canvas,
    controls: [Canvas; 4],
    overlay: Option<(OverlayKey, Canvas)>,
}

impl UiRenderer {
    pub fn new(w: usize, h: usize) -> Self {
        Self::new_with_insets(w, h, 0.0, DEFAULT_SAFE_BOTTOM)
    }

    pub fn new_with_insets(w: usize, h: usize, safe_top: f32, safe_bottom: f32) -> Self {
        let hf = h as f32;
        Self {
            w,
            h,
            safe_top: safe_top.round() as i32,
            safe_bottom: safe_bottom.round() as i32,
            bg_menu: build_background(w, h, true, safe_top, safe_bottom),
            bg_game: build_background(w, h, false, safe_top, safe_bottom),
            board: build_board(),
            controls: [
                build_controls_cache(hf, safe_bottom, safe_top, 0),
                build_controls_cache(hf, safe_bottom, safe_top, 1),
                build_controls_cache(hf, safe_bottom, safe_top, 2),
                build_controls_cache(hf, safe_bottom, safe_top, 3),
            ],
            overlay: None,
        }
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        if w != self.w || h != self.h {
            *self = Self::new_with_insets(w, h, self.safe_top as f32, self.safe_bottom as f32);
        }
    }

    pub fn render(&mut self, app: &App, target: &mut Canvas) {
        let want_h = target.h;
        let st = app.safe_top.round() as i32;
        let sb = app.safe_bottom.round() as i32;
        if target.w != self.w || want_h != self.h || st != self.safe_top || sb != self.safe_bottom {
            *self = Self::new_with_insets(target.w, want_h, app.safe_top, app.safe_bottom);
        }
        if app.screen == Screen::Menu {
            self.overlay = None;
            target.copy_from_opaque(&self.bg_menu);
            self.draw_menu(app, target);
            return;
        }

        let key = if matches!(app.phase, Phase::GameOver { .. }) {
            Some(OverlayKey::GameOver(app.game_over_key()))
        } else if app.paused {
            Some(OverlayKey::Pause)
        } else {
            None
        };
        if let Some(key) = key {
            let rebuild = self.overlay.as_ref().map(|(k, _)| *k) != Some(key);
            if rebuild {
                let frame = self.build_overlay_frame(app, key);
                self.overlay = Some((key, frame));
            }
            let frame = &self.overlay.as_ref().unwrap().1;
            target.copy_from_opaque(frame);
            match key {
                OverlayKey::Pause => draw_pause_buttons(target, app),
                OverlayKey::GameOver(_) => {
                    draw_game_over_buttons(target, app);
                    let elapsed_s = match app.phase {
                        Phase::GameOver { since } => app.now.saturating_sub(since) as f32 / 1000.0,
                        _ => 0.0,
                    };
                    draw_confetti(target, app, elapsed_s);
                }
            }
            return;
        }

        self.overlay = None;
        target.copy_from_opaque(&self.bg_game);
        self.draw_game(app, target);
    }

    fn build_overlay_frame(&self, app: &App, key: OverlayKey) -> Canvas {
        let mut c = Canvas::new(self.w, self.h);
        c.copy_from_opaque(&self.bg_game);
        self.draw_game(app, &mut c);
        match key {
            OverlayKey::Pause => paint_pause(&mut c, app),
            OverlayKey::GameOver(_) => paint_game_over(&mut c, app),
        }
        c
    }

    // -- Menu ---------------------------------------------------------------

    fn draw_menu(&self, app: &App, c: &mut Canvas) {
        let ml = menu_layout(app.h, app.safe_bottom, app.safe_top);

        // Faint dotted halo behind the title tiles.
        let halo_cy = ml.tiles_y + ml.tile_size * 0.5;
        for i in 0..34 {
            let a = i as f32 * TAU / 34.0 + 0.12;
            let r = 286.0;
            let x = LOGICAL_WIDTH * 0.5 + a.cos() * r;
            let y = halo_cy + a.sin() * r * 0.60;
            if y > 0.0 && y < app.h {
                c.fill_circle(x, y, 2.1, Color::rgba(255, 255, 255, 20));
            }
        }
        c.stroke_circle(LOGICAL_WIDTH * 0.5, halo_cy, 218.0, 1.2, Color::rgba(255, 255, 255, 16));
        c.stroke_circle(LOGICAL_WIDTH * 0.5, halo_cy, 344.0, 1.2, Color::rgba(255, 255, 255, 10));

        // Top-right sound mute/unmute button.
        let mute_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::ToggleMute);
        draw_mute_button(c, ml.mute, app.muted, mute_pressed);

        text::draw_text(
            c,
            SMALL,
            LOGICAL_WIDTH * 0.5,
            ml.eyebrow_y,
            Align::Center,
            4.2,
            "CLASSIC BOARD GAME",
            GOLD,
            0.95,
        );

        // Four chunky title tiles: L U D O.
        let letters = ['L', 'U', 'D', 'O'];
        for (p, letter) in letters.iter().enumerate() {
            draw_title_tile(c, ml.tile_x(p), ml.tiles_y, ml.tile_size, p, *letter);
        }

        // RUST EDITION pill.
        c.fill_round_rect(ml.pill.x, ml.pill.y, ml.pill.w, ml.pill.h, ml.pill.h * 0.5, Color::rgba(255, 138, 76, 28));
        c.stroke_round_rect(ml.pill.x, ml.pill.y, ml.pill.w, ml.pill.h, ml.pill.h * 0.5, 1.6, Color::rgba(255, 138, 76, 155));
        let edition_w = text::text_width(BODY, "RUST EDITION", 4.4);
        let edition_cx = LOGICAL_WIDTH * 0.5 + 9.0;
        c.fill_circle(edition_cx - edition_w * 0.5 - 22.0, ml.pill.cy(), 5.0, ORANGE);
        text::draw_text(
            c,
            BODY,
            edition_cx,
            ml.pill.cy() - 1.0,
            Align::Center,
            4.4,
            "RUST EDITION",
            Color::hex(0xFFB37F),
            1.0,
        );

        text::draw_text(
            c,
            BODY,
            LOGICAL_WIDTH * 0.5,
            ml.tagline_y,
            Align::Center,
            0.15,
            "Roll a 6 to enter · Bring all tokens home",
            MUTED,
            0.95,
        );

        draw_rules_card(c, ml.rules);

        // 1. Primary mode tabs: VS CPU | PASS & PLAY
        draw_segment_shell(c, ml.tabs, 26.0);
        let tab_labels = ["VS CPU", "PASS & PLAY"];
        for (i, label) in tab_labels.iter().enumerate() {
            let selected = (i == 0 && app.mode == GameMode::Cpu)
                || (i == 1 && app.mode == GameMode::PassPlay);
            let want_hit = if i == 0 { Hit::MenuTabCpu } else { Hit::MenuTabPass };
            let pressed = app.press.as_ref().map(|p| p.hit) == Some(want_hit);
            let seg = ml.tab(i);
            let inner = Rect::new(seg.x + 5.0, seg.y + 5.0, seg.w - 10.0, seg.h - 10.0);
            if selected {
                c.fill_round_rect(inner.x, inner.y + 3.0, inner.w, inner.h, 21.0, Color::rgba(0, 0, 0, 75));
                c.fill_round_rect_gradient(
                    inner.x,
                    inner.y,
                    inner.w,
                    inner.h,
                    21.0,
                    Color::hex(0x36478E),
                    Color::hex(0x23306A),
                );
                c.stroke_round_rect(inner.x + 0.5, inner.y + 0.5, inner.w - 1.0, inner.h - 1.0, 20.5, 1.4, Color::rgba(130, 152, 230, 165));
                let tw = text::text_width(H2, label, 1.2);
                let cx = inner.cx() + 18.0;
                draw_button_icon(
                    c,
                    if i == 0 { ButtonIcon::Cpu } else { ButtonIcon::People },
                    cx - tw * 0.5 - 25.0,
                    inner.cy() - 0.5,
                    false,
                );
                text::draw_text(c, H2, cx, inner.cy() - 0.5, Align::Center, 1.2, label, TEXT, 1.0);
            } else {
                if pressed {
                    c.fill_round_rect(inner.x, inner.y, inner.w, inner.h, 21.0, Color::rgba(255, 255, 255, 12));
                }
                text::draw_text(c, H2, inner.cx(), inner.cy() - 0.5, Align::Center, 1.2, label, MUTED, 0.80);
            }
        }

        // 2. Match format selector: 1v1 / 4P FFA / 2v2  OR  2P / 3P / 4P / 2v2
        let format_label = match app.mode {
            GameMode::Cpu => "CPU MATCH MODE",
            GameMode::PassPlay => "PASS & PLAY MODE",
        };
        text::draw_text(
            c,
            SMALL,
            LOGICAL_WIDTH * 0.5,
            ml.format_label_y,
            Align::Center,
            3.2,
            format_label,
            MUTED,
            0.9,
        );
        draw_segment_shell(c, ml.format, 24.0);
        let (fmt_count, fmt_selected, desc) = match app.mode {
            GameMode::Cpu => (CpuMode::ALL.len(), app.cpu_mode.index(), app.cpu_mode.description()),
            GameMode::PassPlay => (PassMode::ALL.len(), app.pass_mode.index(), app.pass_mode.description()),
        };
        for i in 0..fmt_count {
            let label = match app.mode {
                GameMode::Cpu => CpuMode::from_index(i).label(),
                GameMode::PassPlay => PassMode::from_index(i).label(),
            };
            let selected = i == fmt_selected;
            let hit = app.press.as_ref().map(|p| p.hit) == Some(Hit::MenuFormat(i));
            let seg = ml.format_seg(i, fmt_count);
            let inner = Rect::new(seg.x + 5.0, seg.y + 5.0, seg.w - 10.0, seg.h - 10.0);
            if selected {
                c.fill_round_rect(inner.x, inner.y + 3.0, inner.w, inner.h, 19.0, Color::rgba(0, 0, 0, 70));
                c.fill_round_rect_gradient(
                    inner.x,
                    inner.y,
                    inner.w,
                    inner.h,
                    19.0,
                    Color::hex(0xFFE18A),
                    Color::hex(0xFFC64A),
                );
                text::draw_text(c, H2, inner.cx(), inner.cy() - 0.5, Align::Center, 1.0, label, INK, 1.0);
            } else {
                if hit {
                    c.fill_round_rect(inner.x, inner.y, inner.w, inner.h, 19.0, Color::rgba(255, 255, 255, 12));
                }
                text::draw_text(c, H2, inner.cx(), inner.cy() - 0.5, Align::Center, 1.0, label, MUTED, 0.82);
            }
        }

        // 1-line mode description.
        text::draw_text(
            c,
            SMALL,
            LOGICAL_WIDTH * 0.5,
            ml.desc_y,
            Align::Center,
            0.3,
            desc,
            Color::hex(0xD3DBF7),
            0.90,
        );

        // 3. CPU level selector (vs CPU) OR seat preview strip (Pass & Play).
        if app.mode == GameMode::Cpu {
            text::draw_text(
                c,
                SMALL,
                LOGICAL_WIDTH * 0.5,
                ml.level_label_y,
                Align::Center,
                3.2,
                "CPU LEVEL",
                MUTED,
                0.9,
            );
            draw_segment_shell(c, ml.level, 24.0);
            for i in 0..3 {
                let diff = Difficulty::from_index(i);
                let selected = app.difficulty == diff;
                let hit = app.press.as_ref().map(|p| p.hit) == Some(Hit::MenuDifficulty(i));
                let seg = ml.level_seg(i);
                let inner = Rect::new(seg.x + 4.0, seg.y + 5.0, seg.w - 8.0, seg.h - 10.0);
                if selected {
                    c.fill_round_rect(inner.x, inner.y + 3.0, inner.w, inner.h, 19.0, Color::rgba(0, 0, 0, 70));
                    c.fill_round_rect_gradient(
                        inner.x,
                        inner.y,
                        inner.w,
                        inner.h,
                        19.0,
                        Color::hex(0xFFE18A),
                        Color::hex(0xFFC64A),
                    );
                    text::draw_text(c, H2, inner.cx(), inner.cy() - 0.5, Align::Center, 1.2, diff.label(), INK, 1.0);
                } else {
                    if hit {
                        c.fill_round_rect(inner.x, inner.y, inner.w, inner.h, 19.0, Color::rgba(255, 255, 255, 12));
                    }
                    text::draw_text(c, H2, inner.cx(), inner.cy() - 0.5, Align::Center, 1.2, diff.label(), MUTED, 0.82);
                }
            }
        } else {
            text::draw_text(
                c,
                SMALL,
                LOGICAL_WIDTH * 0.5,
                ml.level_label_y,
                Align::Center,
                3.2,
                "PLAYERS & CORNERS",
                MUTED,
                0.9,
            );
            draw_seat_preview(c, ml.level, app.pass_mode);
        }

        // 3b. Fast Action Dice toggle pill.
        let fast_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::MenuFastDice);
        draw_fast_dice_toggle(c, ml.fast_dice, app.fast_action_dice, fast_pressed);

        // 4. Primary START button.
        let start_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::MenuStart);
        draw_primary_button(c, ml.start, "START GAME", start_pressed, H1, 1.4, Some(ButtonIcon::Play));

        text::draw_text(
            c,
            SMALL,
            LOGICAL_WIDTH * 0.5,
            ml.tip_y,
            Align::Center,
            0.5,
            "TIP · Safe squares are marked with a star",
            MUTED,
            0.62,
        );
        text::draw_text(
            c,
            SMALL,
            LOGICAL_WIDTH * 0.5,
            ml.footer_y,
            Align::Center,
            0.8,
            "LUDOrust v1.1.1 · Built with Rust",
            MUTED,
            0.46,
        );
    }

    // -- Game ---------------------------------------------------------------

    fn draw_game(&self, app: &App, c: &mut Canvas) {
        let gl = game_layout(app.h, app.safe_bottom, app.safe_top);
        let now = app.now;
        let game = &app.game;
        let current = game.current();

        // Header: tiny brand tiles + wordmark + menu button.
        draw_brand(c, gl.header_y);
        let menu_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::PauseOpen);
        draw_menu_button(c, gl.header_menu, menu_pressed);

        // Player cards.
        for p in 0..4 {
            let active = game.is_active(p)
                && p == current
                && !matches!(app.phase, Phase::GameOver { .. });
            draw_player_card(c, gl.card(p), p, app, active, now);
        }

        // Board artwork (its drop shadow is baked into the background cache).
        c.blit(&self.board, gl.board.x.round() as i32, gl.board.y.round() as i32, 1.0);

        // Dynamic pieces, inactive yard dimming, hints, animations and capture flashes.
        draw_board_overlays(c, app, &gl);

        // Toast over the top edge of the board.
        if let Some(toast) = &app.toast {
            draw_toast(c, toast, &gl, now);
        }

        // Controls.
        draw_controls(c, app, &gl, now, &self.controls);

        // Footer tips (padded above the safe bottom area).
        text::draw_text(
            c,
            SMALL,
            LOGICAL_WIDTH * 0.5,
            gl.tip_y,
            Align::Center,
            0.6,
            "ROLL 6 TO ENTER · EXACT ROLL TO FINISH",
            MUTED,
            0.58,
        );
        text::draw_text(
            c,
            SMALL,
            LOGICAL_WIDTH * 0.5,
            gl.footer_y,
            Align::Center,
            0.8,
            "LUDOrust v1.1.1",
            MUTED,
            0.40,
        );
    }
}

// ---------------------------------------------------------------------------
// Menu components
// ---------------------------------------------------------------------------

fn draw_segment_shell(c: &mut Canvas, r: Rect, radius: f32) {
    c.shadow_round_rect(r.x, r.y + 5.0, r.w, r.h, radius, 12.0, Color::rgba(0, 0, 0, 60));
    c.fill_round_rect_gradient(
        r.x,
        r.y,
        r.w,
        r.h,
        radius,
        Color::hex(0x10183A),
        Color::hex(0x0B1230),
    );
    c.stroke_round_rect(r.x, r.y, r.w, r.h, radius, 1.5, Color::rgba(67, 83, 146, 150));
}

fn draw_seat_preview(c: &mut Canvas, r: Rect, mode: PassMode) {
    draw_segment_shell(c, r, 24.0);
    let (active, _, _) = mode.setup();
    let labels = match mode {
        PassMode::TwoP => ["P1", "--", "P2", "--"],
        PassMode::ThreeP => ["P1", "P2", "P3", "--"],
        PassMode::FourP => ["RED", "GRN", "YEL", "BLU"],
        PassMode::TwoVTwo => ["P1", "P2", "P1", "P2"],
    };
    let w = r.w / 4.0;
    for p in 0..4 {
        let cx = r.x + w * (p as f32 + 0.5);
        let cy = r.cy();
        let on = active[p];
        if on {
            c.fill_circle(cx - 28.0, cy, 8.5, PLAYER_COLORS[p]);
            c.stroke_circle(cx - 28.0, cy, 8.5, 1.4, Color::rgba(255, 255, 255, 95));
            text::draw_text(c, BODY, cx + 10.0, cy - 0.5, Align::Center, 0.8, labels[p], TEXT, 0.96);
        } else {
            c.fill_circle(cx - 28.0, cy, 7.5, Color::rgba(255, 255, 255, 24));
            text::draw_text(c, BODY, cx + 10.0, cy - 0.5, Align::Center, 0.8, labels[p], MUTED_DARK, 0.65);
        }
    }
}

fn draw_fast_dice_toggle(c: &mut Canvas, r: Rect, enabled: bool, pressed: bool) {
    let dy = if pressed { 2.0 } else { 0.0 };
    let y = r.y + dy;
    let (top, bot, border) = if enabled {
        (Color::rgba(36, 49, 102, 238), Color::rgba(20, 29, 66, 244), GOLD.with_alpha(155))
    } else {
        (Color::rgba(22, 29, 58, 225), Color::rgba(13, 18, 40, 234), Color::rgba(74, 86, 128, 130))
    };
    c.fill_round_rect_gradient(r.x, y, r.w, r.h, 22.0, top, bot);
    c.stroke_round_rect(r.x + 0.7, y + 0.7, r.w - 1.4, r.h - 1.4, 21.3, 1.5, border);

    // Mini die icon on the left.
    let dx = r.x + 34.0;
    let dcy = y + r.h * 0.5;
    let die_col = if enabled { GOLD } else { MUTED };
    c.fill_round_rect(dx - 12.0, dcy - 12.0, 24.0, 24.0, 6.0, die_col);
    c.fill_circle(dx - 5.0, dcy - 5.0, 2.3, INK);
    c.fill_circle(dx, dcy, 2.3, INK);
    c.fill_circle(dx + 5.0, dcy + 5.0, 2.3, INK);

    // Label in middle-left.
    let label = if enabled { "FAST ACTION DICE" } else { "CLASSIC FAIR DICE" };
    text::draw_text(
        c,
        BODY,
        r.x + 62.0,
        dcy - 0.5,
        Align::Left,
        0.7,
        label,
        if enabled { TEXT } else { MUTED },
        0.96,
    );

    // Pill switch badge on the right.
    let pill_w = 88.0;
    let pill_h = 34.0;
    let px = r.right() - 16.0 - pill_w;
    let py = dcy - pill_h * 0.5;
    if enabled {
        c.fill_round_rect_gradient(px, py, pill_w, pill_h, 17.0, Color::hex(0xFFE18A), Color::hex(0xFFC64A));
        text::draw_text(c, SMALL, px + pill_w * 0.5, dcy - 0.5, Align::Center, 1.0, "ON", INK, 1.0);
    } else {
        c.fill_round_rect(px, py, pill_w, pill_h, 17.0, Color::rgba(48, 56, 86, 220));
        c.stroke_round_rect(px + 0.5, py + 0.5, pill_w - 1.0, pill_h - 1.0, 16.5, 1.2, MUTED_DARK.with_alpha(150));
        text::draw_text(c, SMALL, px + pill_w * 0.5, dcy - 0.5, Align::Center, 1.0, "OFF", MUTED, 0.9);
    }
}

fn draw_speaker_icon(c: &mut Canvas, cx: f32, cy: f32, muted: bool, color: Color) {
    // Speaker body + cone.
    let bx = cx - 9.0;
    c.fill_round_rect(bx - 5.0, cy - 5.5, 7.0, 11.0, 1.8, color);
    c.fill_polygon(
        &[(bx + 1.0, cy - 5.5), (bx + 9.0, cy - 11.5), (bx + 9.0, cy + 11.5), (bx + 1.0, cy + 5.5)],
        color,
    );
    if muted {
        let sx = cx + 6.5;
        c.line(sx - 5.5, cy - 5.5, sx + 5.5, cy + 5.5, 2.8, ORANGE);
        c.line(sx + 5.5, cy - 5.5, sx - 5.5, cy + 5.5, 2.8, ORANGE);
    } else {
        // Sound waves.
        c.line(cx + 4.5, cy - 5.0, cx + 6.5, cy, 2.4, color.with_alpha(230));
        c.line(cx + 6.5, cy, cx + 4.5, cy + 5.0, 2.4, color.with_alpha(230));
        c.line(cx + 9.5, cy - 9.0, cx + 13.0, cy, 2.4, color.with_alpha(180));
        c.line(cx + 13.0, cy, cx + 9.5, cy + 9.0, 2.4, color.with_alpha(180));
    }
}

fn draw_mute_button(c: &mut Canvas, r: Rect, muted: bool, pressed: bool) {
    let dy = if pressed { 2.0 } else { 0.0 };
    let y = r.y + dy;
    if !pressed {
        c.shadow_round_rect(r.x + 1.0, r.y + 6.0, r.w - 2.0, r.h - 2.0, 28.0, 12.0, Color::rgba(0, 0, 0, 75));
    }
    let (top, bot, border) = if muted {
        (Color::rgba(36, 42, 74, 225), Color::rgba(20, 25, 48, 232), Color::rgba(105, 114, 152, 130))
    } else {
        (Color::rgba(40, 56, 118, 240), Color::rgba(22, 32, 72, 245), GOLD.with_alpha(150))
    };
    c.fill_round_rect_gradient(r.x, y, r.w, r.h, 28.0, top, bot);
    c.stroke_round_rect(r.x + 0.7, y + 0.7, r.w - 1.4, r.h - 1.4, 27.3, 1.6, border);
    let icon_col = if muted { MUTED } else { GOLD };
    draw_speaker_icon(c, r.cx() - 1.0, y + r.h * 0.5, muted, icon_col);
}

fn draw_title_tile(c: &mut Canvas, x: f32, y: f32, size: f32, player: usize, letter: char) {
    let base = PLAYER_COLORS[player];
    let light = PLAYER_LIGHTS[player];
    let dark = PLAYER_DARKS[player];
    let body_h = size - 8.0;
    c.shadow_round_rect(x + 3.0, y + 14.0, size - 6.0, body_h, 25.0, 16.0, Color::rgba(0, 0, 0, 105));
    c.fill_round_rect(x, y + 8.0, size, body_h, 25.0, dark.mix(Color::hex(0x000000), 0.16));
    c.fill_round_rect_gradient(
        x,
        y,
        size,
        body_h,
        25.0,
        light.mix(base, 0.42),
        base.mix(dark, 0.10),
    );
    c.stroke_round_rect(x + 0.6, y + 0.6, size - 1.2, body_h - 1.2, 24.4, 1.6, Color::rgba(255, 255, 255, 62));
    c.fill_round_rect(x + 16.0, y + 8.0, size - 32.0, 13.0, 6.5, Color::rgba(255, 255, 255, 42));
    let text_color = on_player_color(player);
    let shadow = if player == 2 { Color::hex(0xA56C06) } else { dark.mix(Color::hex(0x000000), 0.25) };
    text::draw_text_shadow(
        c,
        TITLE,
        x + size * 0.5,
        y + body_h * 0.5 + 2.0,
        Align::Center,
        0.0,
        &letter.to_string(),
        text_color,
        1.0,
        shadow,
        4.0,
    );
}

fn draw_rules_card(c: &mut Canvas, r: Rect) {
    c.shadow_round_rect(r.x + 2.0, r.y + 8.0, r.w - 4.0, r.h, 26.0, 16.0, Color::rgba(0, 0, 0, 82));
    c.fill_round_rect_gradient(
        r.x,
        r.y,
        r.w,
        r.h,
        26.0,
        Color::rgba(30, 42, 90, 225),
        Color::rgba(17, 25, 58, 232),
    );
    c.stroke_round_rect(r.x, r.y, r.w, r.h, 26.0, 1.5, Color::rgba(74, 92, 158, 150));
    for i in 1..3 {
        let x = r.x + r.w * i as f32 / 3.0;
        c.line(x, r.y + 18.0, x, r.bottom() - 18.0, 1.3, Color::rgba(255, 255, 255, 20));
    }
    let centers = [r.x + r.w / 6.0, r.x + r.w * 0.5, r.x + r.w * 5.0 / 6.0];
    let badge_y = r.y + 39.0;

    draw_badge(c, centers[0], badge_y, GOLD, GOLD_DUST.darken(0.25));
    text::draw_text(c, H2, centers[0], badge_y - 0.5, Align::Center, 0.0, "6", INK, 1.0);

    let capture_red = PLAYER_COLORS[0];
    draw_badge(c, centers[1], badge_y, PLAYER_LIGHTS[0].mix(capture_red, 0.3), PLAYER_DARKS[0]);
    c.stroke_circle(centers[1], badge_y, 9.0, 2.8, Color::rgba(255, 255, 255, 240));
    c.fill_circle(centers[1], badge_y, 3.0, Color::rgba(255, 255, 255, 245));

    draw_badge(c, centers[2], badge_y, PLAYER_LIGHTS[1].mix(PLAYER_COLORS[1], 0.3), PLAYER_DARKS[1]);
    let hx = centers[2];
    let hy = badge_y;
    c.fill_polygon(
        &[(hx - 11.0, hy), (hx, hy - 11.0), (hx + 11.0, hy)],
        Color::rgba(255, 255, 255, 245),
    );
    c.fill_round_rect(hx - 7.5, hy - 1.0, 15.0, 11.0, 2.0, Color::rgba(255, 255, 255, 245));
    c.fill_round_rect(hx - 2.4, hy + 2.8, 4.8, 7.2, 1.4, PLAYER_DARKS[1]);

    let labels = ["ROLL A 6 TO ENTER", "LAND TO CAPTURE", "BRING ALL HOME"];
    for (i, label) in labels.iter().enumerate() {
        text::draw_text(
            c,
            SMALL,
            centers[i],
            r.y + 84.0,
            Align::Center,
            0.3,
            label,
            Color::hex(0xE7EAF8),
            0.95,
        );
    }
}

fn draw_badge(c: &mut Canvas, cx: f32, cy: f32, light: Color, dark: Color) {
    c.fill_circle(cx, cy + 3.0, 20.0, Color::rgba(0, 0, 0, 70));
    c.fill_circle_radial(cx, cy, 20.0, light, dark, -5.0, -6.0);
    c.stroke_circle(cx, cy, 19.5, 1.5, Color::rgba(255, 255, 255, 70));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ButtonIcon {
    Play,
    People,
    Cpu,
}

fn draw_primary_button(
    c: &mut Canvas,
    r: Rect,
    label: &str,
    pressed: bool,
    style: usize,
    tracking: f32,
    icon: Option<ButtonIcon>,
) {
    let dy = if pressed { 4.0 } else { 0.0 };
    let y = r.y + dy;
    if !pressed {
        c.shadow_round_rect(r.x + 3.0, r.y + 14.0, r.w - 6.0, r.h - 4.0, 28.0, 19.0, Color::rgba(0, 0, 0, 100));
    }
    c.fill_round_rect(r.x, r.y + 8.0, r.w, r.h - 8.0, 27.0, GOLD_DUST.darken(0.22));
    c.fill_round_rect_gradient(
        r.x,
        y,
        r.w,
        r.h - 8.0,
        27.0,
        Color::hex(0xFFE38F),
        Color::hex(0xFFC74B),
    );
    c.stroke_round_rect(r.x + 0.6, y + 0.6, r.w - 1.2, r.h - 9.2, 26.4, 1.5, Color::rgba(255, 255, 255, 115));
    c.fill_round_rect(r.x + 26.0, y + 7.0, r.w - 52.0, 14.0, 7.0, Color::rgba(255, 255, 255, 46));

    let cy = y + (r.h - 8.0) * 0.5;
    let tw = text::text_width(style, label, tracking);
    let icon_w = if icon.is_some() { 34.0 } else { 0.0 };
    let gap = if icon.is_some() { 12.0 } else { 0.0 };
    let total = icon_w + gap + tw;
    let start = r.cx() - total * 0.5;
    if let Some(kind) = icon {
        draw_button_icon(c, kind, start + icon_w * 0.5, cy, true);
    }
    text::draw_text(c, style, start + icon_w + gap, cy - 1.0, Align::Left, tracking, label, INK, 1.0);
}

fn draw_secondary_button(
    c: &mut Canvas,
    r: Rect,
    label: &str,
    pressed: bool,
    style: usize,
    tracking: f32,
    icon: Option<ButtonIcon>,
) {
    let dy = if pressed { 4.0 } else { 0.0 };
    let y = r.y + dy;
    if !pressed {
        c.shadow_round_rect(r.x + 3.0, r.y + 13.0, r.w - 6.0, r.h - 4.0, 27.0, 17.0, Color::rgba(0, 0, 0, 85));
    }
    c.fill_round_rect(r.x, r.y + 7.0, r.w, r.h - 7.0, 26.0, Color::hex(0x080D21));
    c.fill_round_rect_gradient(
        r.x,
        y,
        r.w,
        r.h - 7.0,
        26.0,
        Color::hex(0x2C3B79),
        Color::hex(0x1B2653),
    );
    c.stroke_round_rect(r.x + 0.6, y + 0.6, r.w - 1.2, r.h - 8.2, 25.4, 1.5, Color::rgba(99, 118, 190, 160));
    c.fill_round_rect(r.x + 26.0, y + 7.0, r.w - 52.0, 12.0, 6.0, Color::rgba(255, 255, 255, 16));

    let cy = y + (r.h - 7.0) * 0.5;
    let tw = text::text_width(style, label, tracking);
    let icon_w = if icon.is_some() { 34.0 } else { 0.0 };
    let gap = if icon.is_some() { 12.0 } else { 0.0 };
    let total = icon_w + gap + tw;
    let start = r.cx() - total * 0.5;
    if let Some(kind) = icon {
        draw_button_icon(c, kind, start + icon_w * 0.5, cy, false);
    }
    text::draw_text(c, style, start + icon_w + gap, cy - 1.0, Align::Left, tracking, label, TEXT, 1.0);
}

fn draw_button_icon(c: &mut Canvas, kind: ButtonIcon, cx: f32, cy: f32, primary: bool) {
    match kind {
        ButtonIcon::Play => {
            c.fill_polygon(
                &[(cx - 8.0, cy - 11.0), (cx - 8.0, cy + 11.0), (cx + 12.0, cy)],
                INK.with_alpha(235),
            );
        }
        ButtonIcon::People => {
            let c1 = if primary { INK } else { GOLD };
            let c2 = if primary { INK.with_alpha(150) } else { ORANGE };
            let px = cx + 7.0;
            c.fill_circle(px, cy - 7.0, 5.0, c2);
            c.fill_round_rect(px - 8.5, cy, 17.0, 10.0, 5.0, c2);
            let px = cx - 6.0;
            c.fill_circle(px, cy - 7.0, 5.2, c1);
            c.fill_round_rect(px - 9.0, cy, 18.0, 10.0, 5.0, c1);
        }
        ButtonIcon::Cpu => {
            let col = if primary { INK } else { GOLD };
            c.fill_round_rect(cx - 8.5, cy - 8.5, 17.0, 17.0, 4.0, col);
            c.fill_round_rect(cx - 4.0, cy - 4.0, 8.0, 8.0, 2.0, Color::hex(0x23306A));
            for d in [-4.5_f32, 4.5] {
                c.line(cx + d, cy - 12.0, cx + d, cy - 8.5, 2.0, col);
                c.line(cx + d, cy + 8.5, cx + d, cy + 12.0, 2.0, col);
                c.line(cx - 12.0, cy + d, cx - 8.5, cy + d, 2.0, col);
                c.line(cx + 8.5, cy + d, cx + 12.0, cy + d, 2.0, col);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Background and board cache
// ---------------------------------------------------------------------------

fn build_background(w: usize, h: usize, menu: bool, safe_top: f32, safe_bottom: f32) -> Canvas {
    let mut c = Canvas::new(w, h);
    let hf = h.max(2) as f32;
    for y in 0..h {
        let t = y as f32 / (hf - 1.0);
        let tt = t * t * (3.0 - 2.0 * t);
        let col = BG_TOP.mix(BG_BOTTOM, 0.25 + tt * 0.75);
        let start = y * w * 4;
        for px in c.pixels[start..start + w * 4].chunks_exact_mut(4) {
            px[0] = col.r;
            px[1] = col.g;
            px[2] = col.b;
            px[3] = 255;
        }
    }

    if menu {
        c.radial_glow(w as f32 * 0.88, hf * 0.08, hf * 0.34, Color::hex(0x3D5BFF), 0.30);
        c.radial_glow(w as f32 * 0.02, hf * 0.42, hf * 0.28, Color::hex(0xFF5D4A), 0.12);
        c.radial_glow(w as f32 * 0.92, hf * 0.78, hf * 0.32, Color::hex(0x14B88A), 0.10);
        c.radial_glow(w as f32 * 0.35, hf * 0.96, hf * 0.30, Color::hex(0x6A4DFF), 0.12);
    } else {
        let gl = game_layout(hf, safe_bottom, safe_top);
        c.radial_glow(w as f32 * 0.5, gl.board.cy(), 560.0, Color::hex(0x3A5CFF), 0.24);
        c.radial_glow(w as f32 * 0.02, hf * 0.18, hf * 0.25, Color::hex(0xFF5D4A), 0.09);
        c.radial_glow(w as f32 * 0.98, hf * 0.82, hf * 0.27, Color::hex(0x18B58A), 0.08);
        c.radial_glow(w as f32 * 0.5, hf * 1.02, hf * 0.25, Color::hex(0x6A4DFF), 0.12);
    }

    let mut rng = Rng::from_seed(if menu { 0x51A7_2026 } else { 0xB0A2_D00D });
    for _ in 0..70 {
        let x = rng.next_f32() * w as f32;
        let y = rng.next_f32() * hf;
        let r = 0.7 + rng.next_f32() * 1.1;
        let a = 7 + (rng.next_f32() * 14.0) as u8;
        c.fill_circle(x, y, r, Color::rgba(255, 255, 255, a));
    }

    if !menu {
        let gl = game_layout(hf, safe_bottom, safe_top);
        c.shadow_round_rect(
            gl.board.x + 2.0,
            gl.board.y + 12.0,
            gl.board.w - 4.0,
            gl.board.h - 4.0,
            36.0,
            26.0,
            Color::rgba(0, 0, 0, 150),
        );
        for p in 0..4 {
            paint_idle_card(&mut c, gl.card(p), p);
        }
    }
    c
}

fn paint_idle_card(c: &mut Canvas, r: Rect, player: usize) {
    let base = PLAYER_COLORS[player];
    c.shadow_round_rect(r.x + 1.0, r.y + 5.0, r.w - 2.0, r.h, 22.0, 10.0, Color::rgba(0, 0, 0, 55));
    c.fill_round_rect_gradient(
        r.x,
        r.y,
        r.w,
        r.h,
        22.0,
        Color::rgba(28, 40, 86, 238),
        Color::rgba(17, 25, 57, 240),
    );
    c.stroke_round_rect(r.x + 0.7, r.y + 0.7, r.w - 1.4, r.h - 1.4, 21.3, 1.5, Color::rgba(65, 82, 145, 160));
    c.fill_round_rect(r.x + 10.0, r.y + 18.0, 4.0, r.h - 36.0, 2.0, base.with_alpha(220));
}

fn cell_rect(gx: f32, gy: f32, cell: f32, col: u8, row: u8, inset: f32) -> Rect {
    Rect::new(
        gx + col as f32 * cell + inset,
        gy + row as f32 * cell + inset,
        cell - inset * 2.0,
        cell - inset * 2.0,
    )
}

fn build_board() -> Canvas {
    let mut c = Canvas::new(688, 688);
    let gx = 10.0_f32;
    let gy = 10.0_f32;
    let cell = 668.0_f32 / 15.0;

    c.fill_round_rect_gradient(0.5, 0.5, 687.0, 687.0, 34.0, BOARD_BG_TOP, BOARD_BG_BOTTOM);
    c.stroke_round_rect(1.0, 1.0, 686.0, 686.0, 33.5, 1.6, Color::rgba(18, 25, 54, 46));

    for p in 0..4 {
        let (uc, ur) = YARD_ORIGINS[p];
        let x = gx + uc * cell;
        let y = gy + ur * cell;
        let size = 6.0 * cell;
        let base = PLAYER_COLORS[p];
        let light = PLAYER_LIGHTS[p];
        let dark = PLAYER_DARKS[p];
        c.fill_round_rect_gradient(
            x,
            y,
            size,
            size,
            23.0,
            light.mix(base, 0.52),
            base.mix(dark, 0.08),
        );
        c.stroke_round_rect(x + 0.7, y + 0.7, size - 1.4, size - 1.4, 22.3, 1.8, dark.with_alpha(110));
        c.stroke_round_rect(x + 2.2, y + 2.2, size - 4.4, size - 4.4, 21.4, 1.0, Color::rgba(255, 255, 255, 54));

        let inset = 0.74 * cell;
        let px = x + inset;
        let py = y + inset;
        let ps = size - inset * 2.0;
        c.fill_round_rect(px, py + 2.0, ps, ps, 20.0, Color::rgba(0, 0, 0, 26));
        c.fill_round_rect_gradient(px, py, ps, ps, 20.0, Color::hex(0xFFFEFB), YARD_PANEL);
        c.stroke_round_rect(px, py, ps, ps, 20.0, 1.6, base.with_alpha(70));

        for slot in 0..4 {
            let (scx, scy) = YARD_SLOTS[slot];
            let cx = gx + (uc + scx) * cell;
            let cy = gy + (ur + scy) * cell;
            c.fill_circle(cx, cy, 0.57 * cell, base.with_alpha(24));
            c.stroke_circle(cx, cy, 0.56 * cell, 3.0, base.with_alpha(185));
        }
    }

    for (index, &(col, row)) in TRACK.iter().enumerate() {
        let cell_idx = index as u8;
        let rect = cell_rect(gx, gy, cell, col, row, 1.55);
        let start_owner = (0..4).find(|&p| START_CELLS[p] == cell_idx);
        let safe_owner = if cell_idx >= 8 && (cell_idx - 8) % 13 == 0 {
            Some(((cell_idx - 8) / 13) as usize)
        } else {
            None
        };

        if let Some(p) = start_owner {
            let base = PLAYER_COLORS[p];
            let top = PLAYER_LIGHTS[p].mix(base, 0.5);
            let bottom = base.mix(PLAYER_DARKS[p], 0.10);
            c.fill_round_rect_gradient(rect.x, rect.y, rect.w, rect.h, 8.0, top, bottom);
            c.stroke_round_rect(rect.x + 0.6, rect.y + 0.6, rect.w - 1.2, rect.h - 1.2, 7.4, 1.4, PLAYER_DARKS[p].with_alpha(150));
            let star = if p == 2 { INK.with_alpha(150) } else { Color::rgba(255, 255, 255, 235) };
            c.fill_star(rect.cx(), rect.cy(), 0.30 * cell, 0.132 * cell, 0.0, star);
        } else if let Some(p) = safe_owner {
            let base = PLAYER_COLORS[p];
            c.fill_round_rect_gradient(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                8.0,
                base.mix(CELL_BG, 0.82),
                base.mix(CELL_BG, 0.68),
            );
            c.stroke_round_rect(
                rect.x + 0.6,
                rect.y + 0.6,
                rect.w - 1.2,
                rect.h - 1.2,
                7.4,
                1.4,
                base.mix(CELL_BORDER, 0.35).with_alpha(255),
            );
            let star = if p == 2 { Color::hex(0xD99B18) } else { base };
            c.fill_star(rect.cx(), rect.cy(), 0.29 * cell, 0.128 * cell, 0.0, star.with_alpha(238));
        } else {
            c.fill_round_rect_gradient(rect.x, rect.y, rect.w, rect.h, 8.0, CELL_BG, Color::hex(0xFCF8F1));
            c.stroke_round_rect(rect.x + 0.6, rect.y + 0.6, rect.w - 1.2, rect.h - 1.2, 7.4, 1.4, CELL_BORDER);
        }
    }

    let inward = [(1.0_f32, 0.0_f32), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
    for p in 0..4 {
        let base = PLAYER_COLORS[p];
        let light = PLAYER_LIGHTS[p];
        let dark = PLAYER_DARKS[p];
        let (dx, dy) = inward[p];
        for &(col, row) in HOME_COLUMNS[p].iter() {
            let rect = cell_rect(gx, gy, cell, col, row, 1.55);
            c.fill_round_rect_gradient(
                rect.x,
                rect.y,
                rect.w,
                rect.h,
                8.0,
                light.mix(base, 0.48),
                base.mix(dark, 0.08),
            );
            c.stroke_round_rect(rect.x + 0.6, rect.y + 0.6, rect.w - 1.2, rect.h - 1.2, 7.4, 1.4, dark.with_alpha(130));
            let cx = rect.cx();
            let cy = rect.cy();
            let tip = (cx + dx * 7.8, cy + dy * 7.8);
            let back = (cx - dx * 2.8, cy - dy * 2.8);
            let perp = (-dy, dx);
            let b1 = (back.0 + perp.0 * 7.2, back.1 + perp.1 * 7.2);
            let b2 = (back.0 - perp.0 * 7.2, back.1 - perp.1 * 7.2);
            let chev = if p == 2 { INK.with_alpha(105) } else { Color::rgba(255, 255, 255, 165) };
            c.line(tip.0, tip.1, b1.0, b1.1, 3.1, chev);
            c.line(tip.0, tip.1, b2.0, b2.1, 3.1, chev);
        }
    }

    let px = gx + 6.0 * cell;
    let py = gy + 6.0 * cell;
    let size = 3.0 * cell;
    c.fill_round_rect(px + 1.0, py + 1.0, size - 2.0, size - 2.0, 23.0, Color::hex(0xFFFCF7));
    c.stroke_round_rect(px + 1.2, py + 1.2, size - 2.4, size - 2.4, 22.8, 1.6, Color::rgba(18, 25, 54, 40));
    let inset = 5.0;
    let x0 = px + inset;
    let x1 = px + size - inset;
    let y0 = py + inset;
    let y1 = py + size - inset;
    let cx = px + size * 0.5;
    let cy = py + size * 0.5;
    c.fill_polygon(&[(x0, y0), (x0, y1), (cx, cy)], PLAYER_COLORS[0]);
    c.fill_polygon(&[(x0, y0), (x1, y0), (cx, cy)], PLAYER_COLORS[1]);
    c.fill_polygon(&[(x1, y0), (x1, y1), (cx, cy)], PLAYER_COLORS[2]);
    c.fill_polygon(&[(x0, y1), (x1, y1), (cx, cy)], PLAYER_COLORS[3]);
    c.line(x0, y0, cx, cy, 2.6, Color::rgba(255, 255, 255, 225));
    c.line(x0, y0, x1, y0, 2.6, Color::rgba(255, 255, 255, 200));
    c.line(x1, y0, cx, cy, 2.6, Color::rgba(255, 255, 255, 225));
    c.line(x1, y1, cx, cy, 2.6, Color::rgba(255, 255, 255, 225));
    c.line(x0, y1, cx, cy, 2.6, Color::rgba(255, 255, 255, 225));
    c.line(x0, y1, x1, y1, 2.6, Color::rgba(255, 255, 255, 200));
    c.fill_circle(cx, cy, 10.0, Color::rgba(255, 255, 255, 235));
    c.fill_circle(cx, cy, 5.0, Color::rgba(18, 25, 54, 36));

    c
}

// ---------------------------------------------------------------------------
// Game components
// ---------------------------------------------------------------------------

fn draw_brand(c: &mut Canvas, header_y: f32) {
    let cy = header_y + 23.0;
    let mut x = 20.0;
    for p in 0..4 {
        c.fill_round_rect(x, cy - 8.5, 17.0, 17.0, 5.5, PLAYER_COLORS[p]);
        c.stroke_round_rect(x + 0.4, cy - 8.1, 16.2, 16.2, 5.2, 1.0, Color::rgba(255, 255, 255, 55));
        x += 20.0;
    }
    let ludo_x = x + 8.0;
    let ludo_w = text::draw_text(c, H1, ludo_x, cy, Align::Left, 2.4, "LUDO", TEXT, 1.0);
    let rust_x = ludo_x + ludo_w + 15.0;
    text::draw_text(c, SMALL, rust_x, cy + 1.0, Align::Left, 2.0, "RUST EDITION", ORANGE, 0.9);
}

fn draw_menu_button(c: &mut Canvas, r: Rect, pressed: bool) {
    let dy = if pressed { 2.0 } else { 0.0 };
    let y = r.y + dy;
    c.fill_round_rect_gradient(
        r.x,
        y,
        r.w,
        r.h,
        18.0,
        Color::rgba(36, 49, 102, 235),
        Color::rgba(21, 30, 68, 240),
    );
    c.stroke_round_rect(r.x + 0.7, y + 0.7, r.w - 1.4, r.h - 1.4, 17.4, 1.5, Color::rgba(88, 107, 177, 170));
    let cy = y + r.h * 0.5;
    let ix = r.x + 21.0;
    for k in 0..3 {
        c.line(ix, cy - 5.0 + k as f32 * 5.0, ix + 15.0, cy - 5.0 + k as f32 * 5.0, 2.2, TEXT.with_alpha(225));
    }
    text::draw_text(c, SMALL, r.right() - 17.0, cy - 0.5, Align::Right, 1.6, "MENU", TEXT, 0.95);
}

fn draw_player_card(c: &mut Canvas, r: Rect, player: usize, app: &App, active: bool, now: u64) {
    let base = PLAYER_COLORS[player];
    let light = PLAYER_LIGHTS[player];
    let dark = PLAYER_DARKS[player];
    let is_in_game = app.game.is_active(player);

    if !is_in_game {
        c.fill_round_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, 21.0, Color::rgba(10, 15, 38, 175));
        text::draw_text(c, H2, r.x + 22.0, r.y + 24.0, Align::Left, 0.2, "OFF", MUTED_DARK, 0.65);
        for k in 0..4 {
            let cx = r.x + 28.0 + k as f32 * 17.0;
            let cy = r.y + 60.0;
            c.stroke_circle(cx, cy, 4.8, 1.4, MUTED_DARK.with_alpha(70));
        }
        return;
    }

    let home = app.game.home_count(player);
    if active {
        let pulse = 0.5 + 0.5 * ((now as f32 / 520.0) * TAU).sin();
        let glow = base.with_alpha((95.0 + pulse * 38.0) as u8);
        c.shadow_round_rect(r.x + 2.0, r.y + 6.0, r.w - 4.0, r.h, 22.0, 18.0, glow);
        c.fill_round_rect(r.x, r.y + 4.0, r.w, r.h, 22.0, dark.mix(Color::hex(0x000000), 0.18));
        c.fill_round_rect_gradient(r.x, r.y, r.w, r.h - 3.0, 22.0, light.mix(base, 0.30), base.mix(dark, 0.10));
        c.stroke_round_rect(r.x + 0.7, r.y + 0.7, r.w - 1.4, r.h - 4.4, 21.3, 1.5, Color::rgba(255, 255, 255, 85));
        c.fill_round_rect(r.x + 14.0, r.y + 6.0, r.w - 28.0, 10.0, 5.0, Color::rgba(255, 255, 255, 36));
    }

    let on_color = on_player_color(player);
    let name = app.player_name(player);
    let pad = if active { 14.0 } else { 22.0 };
    let name_color = if active { on_color } else { TEXT.with_alpha(230) };
    let count_color = if active { on_color.with_alpha(210) } else { MUTED };

    text::draw_text(c, H2, r.x + pad, r.y + 24.0, Align::Left, 0.2, name, name_color, 1.0);
    let count = format!("{home}/4");
    text::draw_text(c, BODY, r.right() - pad, r.y + 25.0, Align::Right, 0.2, &count, count_color, 1.0);

    for k in 0..4 {
        let cx = r.x + pad + 6.0 + k as f32 * 17.0;
        let cy = r.y + 60.0;
        let filled = k < home;
        if filled {
            let col = if active { on_color } else { base };
            c.fill_circle(cx, cy + 1.0, 6.0, Color::rgba(0, 0, 0, 38));
            c.fill_circle_radial(cx, cy, 6.0, col.lighten(0.25), col, -1.5, -2.0);
        } else {
            let ring = if active { on_color.with_alpha(105) } else { base.with_alpha(190) };
            c.fill_circle(cx, cy, 5.2, if active { on_color.with_alpha(28) } else { Color::rgba(255, 255, 255, 10) });
            c.stroke_circle(cx, cy, 5.2, 1.8, ring);
        }
    }

    if app.game.is_team_mode() {
        let tag = if app.game.team(player) == 0 { "T1" } else { "T2" };
        let tag_col = if active { on_color.with_alpha(215) } else { base.lighten(0.18) };
        text::draw_text(c, SMALL, r.right() - pad, r.y + 60.0, Align::Right, 0.4, tag, tag_col, 0.92);
    }
}

fn draw_token(c: &mut Canvas, cx: f32, cy: f32, r: f32, player: usize, alpha: f32) {
    let base = PLAYER_COLORS[player];
    let light = PLAYER_LIGHTS[player];
    let dark = PLAYER_DARKS[player];
    let rim = if player == 2 { dark.mix(Color::hex(0x5B3A00), 0.35) } else { dark.mix(Color::hex(0x000000), 0.22) };
    if alpha >= 0.99 {
        c.fill_ellipse(cx, cy + r * 0.34, r * 1.02, r * 0.82, Color::rgba(6, 10, 25, 70));
    }
    c.fill_circle(cx, cy, r, rim.with_alpha((255.0 * alpha) as u8));
    let inner_r = (r - (r * 0.14).max(1.8)).max(1.5);
    c.fill_circle_radial(
        cx,
        cy - r * 0.04,
        inner_r,
        light.mix(base, 0.34).with_alpha((255.0 * alpha) as u8),
        base.mix(dark, 0.10).with_alpha((255.0 * alpha) as u8),
        -r * 0.34,
        -r * 0.40,
    );
    if r >= 9.0 {
        c.stroke_circle(cx, cy, inner_r * 0.60, (r * 0.075).max(1.2), Color::rgba(255, 255, 255, (58.0 * alpha) as u8));
        c.fill_ellipse(cx - r * 0.28, cy - r * 0.38, r * 0.28, r * 0.16, Color::rgba(255, 255, 255, (105.0 * alpha) as u8));
        c.fill_ellipse(cx + r * 0.10, cy + r * 0.55, r * 0.42, r * 0.12, Color::rgba(0, 0, 0, (26.0 * alpha) as u8));
    }
}

fn draw_board_overlays(c: &mut Canvas, app: &App, gl: &GameLayout) {
    let game = &app.game;
    let current = game.current();
    let now = app.now;
    let cell = gl.cell();

    // Gently dim inactive corner yards so players immediately see who is playing.
    for p in 0..4 {
        if !game.is_active(p) {
            let (uc, ur) = YARD_ORIGINS[p];
            let (x, y) = gl.grid_to_screen(uc, ur);
            c.fill_round_rect(x, y, 6.0 * cell, 6.0 * cell, 23.0, Color::rgba(14, 20, 46, 155));
        }
    }

    struct TokenView {
        player: usize,
        token: usize,
        progress: i8,
        sx: f32,
        sy: f32,
        radius: f32,
        group_index: usize,
        group_count: usize,
    }

    let (moving, pending_caps) = match &app.phase {
        Phase::Moving { token, captures, .. } => (Some(*token), captures.as_slice()),
        _ => (None, &[][..]),
    };

    let mut raw: Vec<(usize, usize, i8, f32, f32)> = Vec::new();
    for p in 0..4 {
        if !game.is_active(p) {
            continue;
        }
        for t in 0..4 {
            if p == current && moving == Some(t) {
                continue;
            }
            // Keep a just-captured token visually on its tile until the
            // attacking token finishes hopping onto it.
            let progress = pending_caps
                .iter()
                .find(|cap| cap.player == p && cap.token == t)
                .map(|cap| cap.progress)
                .unwrap_or_else(|| game.token(p, t));
            let (gx, gy) = Game::token_grid_pos(p, t, progress);
            raw.push((p, t, progress, gx, gy));
        }
    }

    let mut views: Vec<TokenView> = Vec::new();
    for (i, &(p, t, progress, gx, gy)) in raw.iter().enumerate() {
        let same: Vec<usize> = raw
            .iter()
            .enumerate()
            .filter(|(_, (_, _, _, x, y))| (x - gx).abs() < 0.01 && (y - gy).abs() < 0.01)
            .map(|(j, _)| j)
            .collect();
        let group_count = same.len();
        let group_index = same.iter().position(|&j| j == i).unwrap_or(0);
        let finished = progress == FINISH;
        let base_r = if finished { 0.155 * cell } else { 15.6 };
        let (sx, sy) = gl.grid_to_screen(gx, gy);
        views.push(TokenView {
            player: p,
            token: t,
            progress,
            sx,
            sy,
            radius: base_r,
            group_index,
            group_count,
        });
    }

    let mut final_pos: Vec<(f32, f32, f32)> = Vec::with_capacity(views.len());
    for v in &views {
        if v.group_count > 1 {
            let n = v.group_count;
            let i = v.group_index as f32 - (n - 1) as f32 * 0.5;
            let ox = i * 5.7;
            let oy = -i * 3.9;
            let shrink = if n >= 3 { 0.82 } else { 0.92 };
            let r = v.radius * shrink;
            final_pos.push((v.sx + ox, v.sy + oy, r));
        } else {
            final_pos.push((v.sx, v.sy, v.radius));
        }
    }

    // Move hints for a human choosing a token.
    let human_choose = matches!(app.phase, Phase::Choose { .. }) && !app.is_cpu[current];
    if human_choose {
        let moves = game.legal_moves();
        let pulse = 0.5 + 0.5 * ((now as f32 / 360.0) * TAU).sin();
        let pressed_index = match app.press.as_ref().map(|p| p.hit) {
            Some(Hit::Token(idx)) => Some(idx),
            _ => None,
        };

        let mut dests: Vec<(i32, i32, f32, f32)> = Vec::new();
        for mv in moves {
            let (dgx, dgy) = Game::token_grid_pos(current, mv.token, mv.to);
            let (dsx, dsy) = gl.grid_to_screen(dgx, dgy);
            let key = ((dgx * 100.0).round() as i32, (dgy * 100.0).round() as i32);
            if !dests.iter().any(|(kx, ky, _, _)| *kx == key.0 && *ky == key.1) {
                dests.push((key.0, key.1, dsx, dsy));
            }
        }
        for &(_, _, dsx, dsy) in &dests {
            c.fill_circle(dsx, dsy, 15.0, Color::rgba(255, 209, 92, 34));
            c.stroke_circle(dsx, dsy, 13.0 + pulse * 1.5, 2.6, GOLD.with_alpha(215));
            c.fill_circle(dsx, dsy, 3.2, GOLD.with_alpha(230));
        }

        for (move_index, mv) in moves.iter().enumerate() {
            let view_index = views
                .iter()
                .position(|v| v.player == current && v.token == mv.token && v.progress < FINISH);
            let Some(vi) = view_index else { continue };
            let (sx, sy, r) = final_pos[vi];
            let pressed = pressed_index == Some(move_index);
            let rr = r + 6.5 + pulse * 2.0 + if pressed { 2.0 } else { 0.0 };
            c.fill_circle(sx, sy, rr + 4.0, GOLD.with_alpha(if pressed { 55 } else { 36 }));
            c.stroke_circle(sx, sy, rr, if pressed { 4.2 } else { 3.2 }, GOLD.with_alpha(if pressed { 255 } else { 238 }));
            let by = sy - rr - 10.0 - pulse * 2.5;
            c.fill_polygon(
                &[(sx - 6.5, by - 2.0), (sx + 6.5, by - 2.0), (sx, by + 7.5)],
                GOLD.with_alpha(240),
            );
        }
    }

    for pass in 0..2 {
        for (idx, view) in views.iter().enumerate() {
            let is_finished = view.progress == FINISH;
            if (pass == 0) != is_finished {
                continue;
            }
            let (sx, sy, r) = final_pos[idx];
            draw_token(c, sx, sy, r, view.player, 1.0);
        }
    }

    // Expanding capture ring bursts.
    for flash in &app.capture_flashes {
        let age = now.saturating_sub(flash.since) as f32;
        let t = (age / flash.duration.max(1) as f32).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - t) * (1.0 - t);
        let (sx, sy) = gl.grid_to_screen(flash.gx, flash.gy);
        let alpha = (1.0 - t).max(0.0);
        let rr = 14.0 + ease * 34.0;
        c.stroke_circle(sx, sy, rr, 4.2 * alpha + 1.0, GOLD.with_alpha((240.0 * alpha) as u8));
        c.stroke_circle(sx, sy, rr * 0.68, 3.0 * alpha + 0.5, flash.color.with_alpha((210.0 * alpha) as u8));
    }

    // Animated token hopping smoothly tile-by-tile along a parabolic arc.
    if let Phase::Moving { token, path, since, duration_ms, .. } = &app.phase {
        if path.len() >= 2 {
            let elapsed = now.saturating_sub(*since) as f32;
            let t = (elapsed / duration_ms.max(1.0)).clamp(0.0, 1.0);
            let segments = (path.len() - 1) as f32;
            let f = t * segments;
            let seg = (f.floor() as usize).min(path.len() - 2);
            let local = (f - seg as f32).clamp(0.0, 1.0);
            // Smoothstep horizontally, crisp parabolic arc vertically.
            let eased = local * local * (3.0 - 2.0 * local);
            let arc = 4.0 * local * (1.0 - local);
            let (ax, ay) = path[seg];
            let (bx, by) = path[seg + 1];
            let gx = ax + (bx - ax) * eased;
            let gy = ay + (by - ay) * eased;
            let (sx, sy) = gl.grid_to_screen(gx, gy);
            let dist = (bx - ax).hypot(by - ay);
            let hop_peak = if dist > 2.0 { 28.0 } else { 18.0 };
            let hop = arc * hop_peak;

            let finish_xy = Game::token_grid_pos(current, *token, FINISH);
            let final_home = seg == path.len() - 2 && path.last().copied() == Some(finish_xy);
            let big_r = 16.4 + 2.4 * arc;
            let small_r = 0.155 * cell;
            let radius = if final_home { big_r + (small_r - big_r) * eased } else { big_r };

            // Ground shadow stays on the track and shrinks/softens as the token climbs.
            let shadow_scale = (1.0 - arc * 0.34).max(0.5);
            let shadow_alpha = (66.0 * (1.0 - arc * 0.45)) as u8;
            c.fill_ellipse(
                sx,
                sy + 9.0,
                radius * 0.92 * shadow_scale,
                6.2 * shadow_scale,
                Color::rgba(6, 10, 25, shadow_alpha),
            );
            draw_token(c, sx, sy - hop - 1.5, radius, current, 1.0);
        }
    }
}

fn draw_toast(c: &mut Canvas, toast: &Toast, gl: &GameLayout, now: u64) {
    let age = now.saturating_sub(toast.start);
    if age >= toast.duration {
        return;
    }
    let reveal = (age as f32 / 130.0).clamp(0.0, 1.0).min(((toast.duration - age) as f32 / 280.0).clamp(0.0, 1.0));
    let alpha = reveal.clamp(0.0, 1.0);
    let tw = text::text_width(BODY, &toast.text, 1.1);
    let w = tw + 54.0;
    let h = 44.0;
    let x = gl.board.cx() - w * 0.5;
    let y = gl.board.y + 24.0 - (1.0 - reveal) * 10.0;
    c.shadow_round_rect(x + 2.0, y + 7.0, w - 4.0, h, 22.0, 14.0, Color::rgba(0, 0, 0, (95.0 * alpha) as u8));
    c.fill_round_rect_gradient(
        x,
        y,
        w,
        h,
        22.0,
        Color::rgba(25, 35, 78, (244.0 * alpha) as u8),
        Color::rgba(13, 20, 48, (246.0 * alpha) as u8),
    );
    c.stroke_round_rect(x + 0.7, y + 0.7, w - 1.4, h - 1.4, 21.3, 1.6, toast.accent.with_alpha((190.0 * alpha) as u8));
    let dot_x = x + 23.0;
    c.fill_circle(dot_x, y + h * 0.5, 4.2, toast.accent.with_alpha((240.0 * alpha) as u8));
    text::draw_text(c, BODY, x + 37.0, y + h * 0.5 - 1.0, Align::Left, 1.1, &toast.text, TEXT, alpha);
}

const CONTROLS_PAD_TOP: f32 = 16.0;
const CONTROLS_PAD_BOTTOM: f32 = 40.0;

fn controls_cache_origin(h: f32, safe_bottom: f32, safe_top: f32) -> (f32, f32) {
    let r = game_layout(h, safe_bottom, safe_top).controls;
    (0.0, (r.y - CONTROLS_PAD_TOP).floor())
}

fn build_controls_cache(h: f32, safe_bottom: f32, safe_top: f32, player: usize) -> Canvas {
    let r = game_layout(h, safe_bottom, safe_top).controls;
    let (_, oy) = controls_cache_origin(h, safe_bottom, safe_top);
    let top = r.y - oy;
    let height = (top + r.h + CONTROLS_PAD_BOTTOM).ceil() as usize;
    let mut c = Canvas::new(LOGICAL_WIDTH as usize, height);
    let x = r.x;
    let y = top;
    c.shadow_round_rect(x + 2.0, y + 10.0, r.w - 4.0, r.h, 32.0, 22.0, Color::rgba(0, 0, 0, 105));
    c.fill_round_rect_gradient(
        x,
        y,
        r.w,
        r.h,
        32.0,
        Color::rgba(31, 43, 90, 244),
        Color::rgba(15, 23, 54, 246),
    );
    c.stroke_round_rect(x + 0.8, y + 0.8, r.w - 1.6, r.h - 1.6, 31.2, 1.6, Color::rgba(74, 94, 166, 165));
    c.radial_glow(x + 70.0, y + 20.0, 170.0, PLAYER_COLORS[player], 0.10);
    c
}

#[allow(clippy::too_many_arguments)]
fn draw_controls(c: &mut Canvas, app: &App, gl: &GameLayout, now: u64, cache: &[Canvas; 4]) {
    let r = gl.controls;
    let game = &app.game;
    let current = game.current();
    let human = !app.is_cpu[current];
    let accent = PLAYER_LIGHTS[current];

    let (ox, oy) = controls_cache_origin(app.h, app.safe_bottom, app.safe_top);
    c.blit(&cache[current], ox as i32, oy as i32, 1.0);

    let turn_label = app.turn_label(current);

    let (title, subtitle): (&str, &str) = match &app.phase {
        Phase::Roll { .. } => {
            if human {
                ("ROLL THE DICE", "Tap the dice. A 6 brings a token out.")
            } else {
                ("THINKING...", "Your opponent is about to roll.")
            }
        }
        Phase::Rolling { .. } => ("ROLLING...", "Tumbling to a stop..."),
        Phase::Choose { .. } => {
            if human {
                ("YOUR MOVE", "Tap a glowing token to move it.")
            } else {
                ("CHOOSING A MOVE", "Your opponent is scanning the board.")
            }
        }
        Phase::Moving { .. } => {
            if human {
                ("MOVING...", "Watch your token hop across the board.")
            } else {
                ("MOVING...", "Watch your opponent's token hop.")
            }
        }
        Phase::Settle { reason, .. } => match reason {
            SettleReason::TripleSix => ("THREE SIXES!", "Three 6s in a row forfeit the turn."),
            SettleReason::NoMoves => ("NO MOVES", "Turn passes to the next player."),
            SettleReason::RoundOver => ("ROUND OVER", "Let's see who takes the crown."),
        },
        Phase::GameOver { .. } => ("ALL HOME!", "Let's see who takes the crown."),
        Phase::Idle => ("LET'S PLAY", "Roll a 6 to enter the board."),
    };

    let label_x = r.x + 28.0;
    let label_y = r.y + 34.0;
    c.fill_circle(label_x + 5.0, label_y, 5.0, PLAYER_COLORS[current]);
    c.stroke_circle(label_x + 5.0, label_y, 7.5, 1.3, accent.with_alpha(90));
    text::draw_text(c, SMALL, label_x + 18.0, label_y - 0.5, Align::Left, 1.6, &turn_label, accent, 1.0);

    text::draw_text(c, H1, r.x + 28.0, r.y + 78.0, Align::Left, 0.9, title, TEXT, 1.0);
    text::draw_text(c, BODY, r.x + 28.0, r.y + 115.0, Align::Left, 0.05, subtitle, MUTED, 0.94);

    let die_cx = r.right() - 92.0;
    let die_cy = r.y + 92.0;
    let can_roll = matches!(app.phase, Phase::Roll { .. }) && human;
    let pressed_roll = app.press.as_ref().map(|p| p.hit) == Some(Hit::Roll);

    match &app.phase {
        Phase::Rolling { since, face } => {
            let elapsed = now.saturating_sub(*since) as f32;
            let total = crate::app::ROLL_ANIM_MS as f32;
            let p = (elapsed / total).clamp(0.0, 1.0);

            // Fast tumble flipping faces early, slowing to reveal the real roll.
            let cycle = [3u8, 5, 2, 6, 1, 4, 2, 6, 3, 1, 5];
            let flip_phase = (p * p * 1.4).min(1.0);
            let idx = ((1.0 - (1.0 - flip_phase) * (1.0 - flip_phase)) * 10.0) as usize;
            let shown = if p >= 0.78 { *face } else { cycle[idx % cycle.len()] };

            // Quick damped spin + vertical bounce arc + 3D-like flip squash.
            let decay = (1.0 - p).max(0.0);
            let angle = if p < 0.82 {
                p * TAU * 1.75
            } else {
                // Tiny settle wobble after locking onto the face.
                let s = (p - 0.82) / 0.18;
                (s * PI * 2.0).sin() * 0.14 * (1.0 - s)
            };
            let bounce_env = if p < 0.82 {
                (p / 0.82 * PI).sin()
            } else {
                0.0
            };
            let lift_y = -bounce_env * 24.0;
            let scale_pop = if p >= 0.80 {
                let s = (p - 0.80) / 0.20;
                1.0 + (s * PI).sin() * 0.12
            } else {
                0.96 + 0.12 * bounce_env
            };
            let squash_x = if p < 0.78 {
                0.76 + 0.24 * (p * TAU * 3.0).cos().abs()
            } else {
                1.0
            };
            let size = 108.0 * scale_pop;
            let shadow_alpha = (75.0 * (1.0 - bounce_env * 0.45)) as u8;
            c.fill_ellipse(
                die_cx,
                die_cy + 48.0,
                42.0 * (1.0 - bounce_env * 0.28) * squash_x,
                9.0 * (1.0 - bounce_env * 0.22),
                Color::rgba(0, 0, 0, shadow_alpha),
            );
            let _ = decay;
            draw_die_rotated(c, die_cx, die_cy + lift_y, size, squash_x, angle, shown, 1.0);
        }
        _ => {
            let idle = if game.dice() == 0 { 5 } else { game.dice() };
            let (die_alpha, wobble_y, die_size) = if can_roll {
                let pulse = 0.5 + 0.5 * ((now as f32 / 480.0) * TAU).sin();
                let size = 108.0 + pulse * 3.0;
                let y = (now as f32 / 380.0).sin() * 3.0 + if pressed_roll { 4.0 } else { 0.0 };
                (1.0, y, size)
            } else {
                (0.48, 0.0, 104.0)
            };
            if can_roll {
                let pulse = 0.5 + 0.5 * ((now as f32 / 480.0) * TAU).sin();
                c.radial_glow(die_cx, die_cy, 94.0, GOLD, 0.18 + pulse * 0.08);
                c.stroke_circle(die_cx, die_cy, 65.0 + pulse * 3.0, 2.2, GOLD.with_alpha((130.0 + pulse * 70.0) as u8));
            }
            draw_die(c, die_cx, die_cy + wobble_y, die_size, idle, die_alpha);
        }
    }

    let caption = match &app.phase {
        Phase::Roll { .. } if human => Some(("TAP TO ROLL", GOLD, 1.0)),
        Phase::Roll { .. } => Some(("OPPONENT'S ROLL", MUTED, 0.78)),
        Phase::Rolling { .. } => Some(("ROLLING...", GOLD, 0.95)),
        Phase::Choose { .. } if human => Some(("PICK A TOKEN", GOLD, 0.96)),
        Phase::Choose { .. } => Some(("THINKING...", MUTED, 0.78)),
        Phase::Moving { .. } => Some(("MOVING...", MUTED, 0.78)),
        _ => None,
    };
    if let Some((caption, col, a)) = caption {
        text::draw_text(c, SMALL, die_cx, r.y + 172.0, Align::Center, 1.5, caption, col, a);
    }
}

fn die_pips(face: u8) -> &'static [(f32, f32)] {
    match face {
        1 => &[(0.0, 0.0)],
        2 => &[(-1.0, -1.0), (1.0, 1.0)],
        3 => &[(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)],
        4 => &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)],
        5 => &[(-1.0, -1.0), (1.0, -1.0), (0.0, 0.0), (-1.0, 1.0), (1.0, 1.0)],
        _ => &[(-1.0, -1.0), (1.0, -1.0), (-1.0, 0.0), (1.0, 0.0), (-1.0, 1.0), (1.0, 1.0)],
    }
}

/// Rotated / tumbling die renderer for smooth roll animations.
#[allow(clippy::too_many_arguments)]
fn draw_die_rotated(
    c: &mut Canvas,
    cx: f32,
    cy: f32,
    size: f32,
    squash_x: f32,
    angle: f32,
    face: u8,
    alpha: f32,
) {
    let w = size * squash_x.clamp(0.45, 1.0);
    let h = size;
    let radius = size * 0.235 * squash_x.clamp(0.55, 1.0);
    let a8 = (255.0 * alpha) as u8;

    // Thick side rim slightly offset downward for 3D tumble feel.
    c.fill_round_rect_rot(cx, cy + size * 0.055, w, h, radius, angle, Color::hex(0xBEB19D).with_alpha(a8));
    c.fill_round_rect_rot(cx, cy, w, h - size * 0.055, radius, angle, Color::hex(0xFFFDF8).with_alpha(a8));
    // Soft rotated inner face tint.
    c.fill_round_rect_rot(
        cx,
        cy,
        w - size * 0.08,
        h - size * 0.13,
        (radius - 3.0).max(2.0),
        angle,
        Color::hex(0xF6EDE0).with_alpha((120.0 * alpha) as u8),
    );

    let (sin_a, cos_a) = angle.sin_cos();
    let face = if (1..=6).contains(&face) { face } else { 5 };
    let gx = size * 0.25 * squash_x;
    let gy = size * 0.25;
    let pip_r = size * (if face == 1 { 0.115 } else { 0.083 });
    for &(dx, dy) in die_pips(face) {
        let lx = dx * gx;
        let ly = dy * gy - size * 0.02;
        let px = cx + lx * cos_a - ly * sin_a;
        let py = cy + lx * sin_a + ly * cos_a;
        let pip_col = if face == 1 { Color::hex(0xE8513C) } else { INK };
        c.fill_circle(px, py, pip_r * (0.72 + 0.28 * squash_x), pip_col.with_alpha(a8));
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_die(c: &mut Canvas, cx: f32, cy: f32, size: f32, face: u8, alpha: f32) {
    let half = size * 0.5;
    let radius = size * 0.235;
    let a8 = (255.0 * alpha) as u8;
    if alpha > 0.8 {
        c.fill_ellipse(cx, cy + half * 0.92, half * 0.78, half * 0.18, Color::rgba(0, 0, 0, (75.0 * alpha) as u8));
    }
    c.fill_round_rect(
        cx - half,
        cy - half + size * 0.055,
        size,
        size,
        radius,
        Color::hex(0xBEB19D).with_alpha(a8),
    );
    c.fill_round_rect_gradient(
        cx - half,
        cy - half,
        size,
        size - size * 0.055,
        radius,
        Color::hex(0xFFFEFB).with_alpha(a8),
        Color::hex(0xEFE4D2).with_alpha(a8),
    );
    c.stroke_round_rect(
        cx - half + 0.7,
        cy - half + 0.7,
        size - 1.4,
        size - size * 0.055 - 1.4,
        radius - 0.7,
        1.6,
        Color::rgba(255, 255, 255, (130.0 * alpha) as u8),
    );
    c.fill_round_rect(cx - half + size * 0.16, cy - half + size * 0.075, size * 0.68, size * 0.085, size * 0.042, Color::rgba(255, 255, 255, (80.0 * alpha) as u8));

    let face = if (1..=6).contains(&face) { face } else { 5 };
    let g = size * 0.25;
    let pip_r = size * (if face == 1 { 0.115 } else { 0.083 });
    let face_cy = cy - size * 0.0275;
    for &(dx, dy) in die_pips(face) {
        let px = cx + dx * g;
        let py = face_cy + dy * g;
        let pip_col = if face == 1 { Color::hex(0xE8513C) } else { INK };
        c.fill_circle(px, py + pip_r * 0.10, pip_r, Color::rgba(0, 0, 0, (34.0 * alpha) as u8));
        c.fill_circle(px, py, pip_r, pip_col.with_alpha(a8));
        c.fill_circle(px - pip_r * 0.28, py - pip_r * 0.32, pip_r * 0.28, Color::rgba(255, 255, 255, (45.0 * alpha) as u8));
    }
}

// ---------------------------------------------------------------------------
// Overlays
// ---------------------------------------------------------------------------

fn draw_scrim(c: &mut Canvas, alpha: f32) {
    c.overlay(Color::rgba(4, 7, 20, (255.0 * alpha) as u8));
}

fn paint_pause(c: &mut Canvas, app: &App) {
    let pl = pause_layout(app.h);
    draw_scrim(c, 0.76);
    let r = pl.card;
    c.shadow_round_rect(r.x + 4.0, r.y + 18.0, r.w - 8.0, r.h, 36.0, 34.0, Color::rgba(0, 0, 0, 165));
    c.fill_round_rect_gradient(
        r.x,
        r.y,
        r.w,
        r.h,
        36.0,
        Color::rgba(36, 48, 100, 252),
        Color::rgba(16, 24, 56, 253),
    );
    c.stroke_round_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, 35.0, 1.8, Color::rgba(90, 110, 186, 190));
    c.radial_glow(r.cx(), r.y + 20.0, 240.0, Color::hex(0x4A66FF), 0.18);

    text::draw_text(c, HERO, r.cx(), r.y + 70.0, Align::Center, 1.2, "PAUSED", TEXT, 1.0);
    text::draw_text(c, BODY, r.cx(), r.y + 124.0, Align::Center, 0.1, "Take a breather. The board will wait.", MUTED, 0.95);
}

fn draw_pause_buttons(c: &mut Canvas, app: &App) {
    let pl = pause_layout(app.h);
    let resume_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::PauseResume);
    let restart_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::PauseRestart);
    let mute_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::PauseMute);
    let fast_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::PauseFastDice);
    let quit_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::PauseQuit);
    draw_primary_button(c, pl.resume, "RESUME", resume_pressed, H1, 1.6, None);
    draw_secondary_button(c, pl.restart, "RESTART", restart_pressed, H1, 1.6, None);

    // Sound toggle button (left half).
    let mr = pl.mute;
    let my = mr.y + if mute_pressed { 2.0 } else { 0.0 };
    c.fill_round_rect_gradient(
        mr.x,
        my,
        mr.w,
        mr.h,
        22.0,
        Color::rgba(28, 39, 82, 235),
        Color::rgba(16, 24, 54, 240),
    );
    c.stroke_round_rect(
        mr.x + 0.7,
        my + 0.7,
        mr.w - 1.4,
        mr.h - 1.4,
        21.3,
        1.5,
        if app.muted { Color::rgba(105, 114, 152, 130) } else { GOLD.with_alpha(150) },
    );
    let slabel = if app.muted { "SFX: OFF" } else { "SFX: ON" };
    let scol = if app.muted { MUTED } else { GOLD };
    let tw = text::text_width(BODY, slabel, 0.8);
    let start = mr.cx() - (tw + 32.0) * 0.5;
    draw_speaker_icon(c, start + 8.0, my + mr.h * 0.5, app.muted, scol);
    text::draw_text(c, BODY, start + 34.0, my + mr.h * 0.5 - 0.5, Align::Left, 0.8, slabel, scol, 1.0);

    // Fast Action Dice toggle button (right half).
    let fr = pl.fast_dice;
    let fy = fr.y + if fast_pressed { 2.0 } else { 0.0 };
    c.fill_round_rect_gradient(
        fr.x,
        fy,
        fr.w,
        fr.h,
        22.0,
        Color::rgba(28, 39, 82, 235),
        Color::rgba(16, 24, 54, 240),
    );
    c.stroke_round_rect(
        fr.x + 0.7,
        fy + 0.7,
        fr.w - 1.4,
        fr.h - 1.4,
        21.3,
        1.5,
        if app.fast_action_dice { GOLD.with_alpha(150) } else { Color::rgba(105, 114, 152, 130) },
    );
    let flabel = if app.fast_action_dice { "FAST: ON" } else { "FAIR: ON" };
    let fcol = if app.fast_action_dice { GOLD } else { MUTED };
    text::draw_text(c, BODY, fr.cx(), fy + fr.h * 0.5 - 0.5, Align::Center, 0.8, flabel, fcol, 1.0);

    let qcol = if quit_pressed { ORANGE } else { Color::hex(0xFFA28A) };
    text::draw_text(c, BODY, pl.quit.cx(), pl.quit.cy(), Align::Center, 1.8, "QUIT TO MENU", qcol, 0.96);
}

fn draw_confetti(c: &mut Canvas, app: &App, elapsed_s: f32) {
    let h = app.h;
    for p in &app.confetti {
        let y = (p.y0 + p.speed * elapsed_s).rem_euclid(h + 90.0) - 45.0;
        let x = p.x + (elapsed_s * 2.0 + p.phase).sin() * p.amp;
        let angle = p.phase + elapsed_s * p.spin;
        c.fill_round_rect_rot(x, y, p.w, p.h, p.h * 0.4, angle, p.color.with_alpha(235));
    }
}

fn paint_game_over(c: &mut Canvas, app: &App) {
    let ol = game_over_layout(app.h);
    let winner = app.game.winner().unwrap_or(0);
    let wcol = PLAYER_COLORS[winner];
    let wlight = PLAYER_LIGHTS[winner];
    let wdark = PLAYER_DARKS[winner];

    draw_scrim(c, 0.80);

    let r = ol.card;
    c.shadow_round_rect(r.x + 4.0, r.y + 20.0, r.w - 8.0, r.h, 40.0, 40.0, wcol.with_alpha(95));
    c.fill_round_rect_gradient(
        r.x,
        r.y,
        r.w,
        r.h,
        40.0,
        wdark.mix(Color::hex(0x18224B), 0.62),
        Color::hex(0x0D1430),
    );
    c.stroke_round_rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, r.h - 2.0, 39.0, 2.0, wlight.with_alpha(150));
    c.radial_glow(r.cx(), r.y + 86.0, 230.0, wcol, 0.22);

    let bx = r.cx();
    let by = r.y + 88.0;
    c.fill_circle(bx, by + 6.0, 53.0, Color::rgba(0, 0, 0, 80));
    c.fill_circle_radial(bx, by, 50.0, wlight.mix(wcol, 0.35), wdark, -14.0, -16.0);
    c.stroke_circle(bx, by, 50.0, 3.2, GOLD);
    c.stroke_circle(bx, by, 41.5, 1.4, Color::rgba(255, 255, 255, 75));
    if app.game.is_team_mode() {
        let partner = (winner + 2) % 4;
        c.stroke_circle(bx, by, 56.0, 2.5, PLAYER_COLORS[partner].with_alpha(200));
    }
    let crown_col = on_player_color(winner);
    let cw = 25.0;
    let crown = [
        (bx - cw, by + 8.0),
        (bx - cw, by - 12.0),
        (bx - cw * 0.50, by - 1.0),
        (bx, by - 17.0),
        (bx + cw * 0.50, by - 1.0),
        (bx + cw, by - 12.0),
        (bx + cw, by + 8.0),
    ];
    c.fill_polygon(&crown, crown_col.with_alpha(240));
    c.fill_round_rect(bx - cw, by + 7.0, cw * 2.0, 5.5, 2.5, crown_col.with_alpha(240));
    for (tx, ty) in [(bx - cw, by - 13.0), (bx, by - 18.0), (bx + cw, by - 13.0)] {
        c.fill_circle(tx, ty, 3.2, crown_col.with_alpha(240));
    }

    text::draw_text(c, SMALL, r.cx(), r.y + 160.0, Align::Center, 4.2, "GAME OVER", GOLD, 0.95);

    let (heading, sub) = app.victory_text(winner);
    text::draw_text_shadow(
        c,
        HERO,
        r.cx(),
        r.y + 208.0,
        Align::Center,
        1.0,
        &heading,
        wlight,
        1.0,
        Color::rgba(0, 0, 0, 150),
        4.0,
    );
    text::draw_text(c, BODY, r.cx(), r.y + 252.0, Align::Center, 0.1, &sub, Color::hex(0xE3E7F7), 0.92);
}

fn draw_game_over_buttons(c: &mut Canvas, app: &App) {
    let ol = game_over_layout(app.h);
    let again_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::GameOverAgain);
    let menu_pressed = app.press.as_ref().map(|p| p.hit) == Some(Hit::GameOverMenu);
    draw_primary_button(c, ol.primary, "PLAY AGAIN", again_pressed, H1, 1.4, None);
    draw_secondary_button(c, ol.secondary, "MAIN MENU", menu_pressed, H1, 1.4, None);
}

#[allow(dead_code)]
fn _touch(_: &Game) {}
