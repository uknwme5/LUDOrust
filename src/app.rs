//! Platform-independent application state: menu, turn flow, animations and taps.

use std::f32::consts::TAU;

use crate::ai::{choose_move, Difficulty};
use crate::game::{Game, PLAYERS};
use crate::render::Color;
use crate::rng::Rng;
use crate::theme::{GOLD, ORANGE, PLAYER_COLORS, PLAYER_LIGHTS};
use crate::ui;

pub const LOGICAL_WIDTH: f32 = 720.0;

pub const CPU_ROLL_DELAY: u64 = 620;
pub const CPU_MOVE_DELAY: u64 = 680;
pub const ROLL_ANIM_MS: u64 = 620;
pub const HUMAN_SINGLE_MOVE_DELAY: u64 = 380;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Menu,
    Game,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameMode {
    Cpu,
    PassPlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettleNext {
    EndTurn,
    GameOver,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettleReason {
    NoMoves,
    TripleSix,
    RoundOver,
}

/// The game-flow phase. Game rules live in [`Game`]; this enum only controls
/// pacing and animation.
#[derive(Clone, Debug)]
pub enum Phase {
    Idle,
    Roll { since: u64 },
    Rolling { since: u64, face: u8 },
    Choose { since: u64 },
    Moving { token: usize, path: Vec<(f32, f32)>, since: u64, duration_ms: f32, extra: bool },
    Settle { until: u64, next: SettleNext, reason: SettleReason },
    GameOver { since: u64 },
}

impl Phase {
    pub fn shift(&mut self, delta: u64) {
        match self {
            Phase::Idle => {}
            Phase::Roll { since }
            | Phase::Rolling { since, .. }
            | Phase::Choose { since }
            | Phase::Moving { since, .. }
            | Phase::GameOver { since } => *since += delta,
            Phase::Settle { until, .. } => *until += delta,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub accent: Color,
    pub start: u64,
    pub duration: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub hit: Hit,
    pub since: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    MenuCpu,
    MenuPass,
    MenuDifficulty(usize),
    PauseOpen,
    PauseResume,
    PauseRestart,
    PauseQuit,
    Roll,
    Token(usize),
    GameOverAgain,
    GameOverMenu,
}

#[derive(Clone, Copy, Debug)]
pub struct Confetti {
    pub x: f32,
    pub y0: f32,
    pub speed: f32,
    pub amp: f32,
    pub phase: f32,
    pub spin: f32,
    pub w: f32,
    pub h: f32,
    pub color: Color,
}

pub struct App {
    /// Logical height for the current window aspect ratio (width is always 720).
    pub h: f32,
    pub screen: Screen,
    pub mode: GameMode,
    pub difficulty: Difficulty,
    pub game: Game,
    pub is_cpu: [bool; PLAYERS],
    pub phase: Phase,
    pub rng: Rng,
    pub paused: bool,
    pub pause_started: u64,
    pub press: Option<Press>,
    pub toast: Option<Toast>,
    pub confetti: Vec<Confetti>,
    pub now: u64,
    pub suspend_started: Option<u64>,
}

impl App {
    pub fn new(h: f32) -> Self {
        Self {
            h: h.max(900.0),
            screen: Screen::Menu,
            mode: GameMode::Cpu,
            difficulty: Difficulty::Normal,
            game: Game::new(),
            is_cpu: [false, true, true, true],
            phase: Phase::Idle,
            rng: Rng::new(),
            paused: false,
            pause_started: 0,
            press: None,
            toast: None,
            confetti: Vec::new(),
            now: 0,
            suspend_started: None,
        }
    }

    pub fn set_height(&mut self, h: f32) {
        self.h = h.max(900.0);
    }

    pub fn current_player(&self) -> usize {
        self.game.current()
    }

    pub fn player_name(&self, player: usize) -> &'static str {
        if self.mode == GameMode::Cpu && player == 0 {
            "YOU"
        } else if self.is_cpu[player] {
            crate::theme::CPU_NAMES[player]
        } else {
            crate::theme::PLAYER_NAMES[player]
        }
    }

    pub fn is_human_turn(&self) -> bool {
        !self.is_cpu[self.game.current()]
    }

    pub fn start_game(&mut self, mode: GameMode, now: u64) {
        self.mode = mode;
        self.is_cpu = match mode {
            GameMode::Cpu => [false, true, true, true],
            GameMode::PassPlay => [false, false, false, false],
        };
        self.game = Game::new();
        self.screen = Screen::Game;
        self.paused = false;
        self.pause_started = 0;
        self.press = None;
        self.toast = None;
        self.confetti.clear();
        self.phase = Phase::Roll { since: now };
        self.now = now;
    }

    pub fn to_menu(&mut self) {
        self.screen = Screen::Menu;
        self.phase = Phase::Idle;
        self.paused = false;
        self.press = None;
        self.toast = None;
        self.confetti.clear();
    }

    pub fn pause(&mut self, now: u64) {
        if self.screen == Screen::Game && !self.paused && !matches!(self.phase, Phase::GameOver { .. }) {
            self.paused = true;
            self.pause_started = now;
            self.press = None;
        }
    }

    pub fn resume(&mut self, now: u64) {
        if self.paused {
            let delta = now.saturating_sub(self.pause_started);
            self.shift_timers(delta);
            self.paused = false;
            self.pause_started = 0;
            self.press = None;
        }
    }

    fn shift_timers(&mut self, delta: u64) {
        if delta == 0 {
            return;
        }
        self.phase.shift(delta);
        if let Some(t) = &mut self.toast {
            t.start += delta;
        }
        if let Some(p) = &mut self.press {
            p.since += delta;
        }
    }

    /// Called by the platform when the activity is paused/backgrounded.
    pub fn suspend(&mut self, now: u64) {
        if self.suspend_started.is_none() {
            self.suspend_started = Some(now);
        }
        self.press = None;
    }

    /// Called when the activity resumes. If the pause menu is open, timers are
    /// frozen by that menu instead, so there is nothing to shift here.
    pub fn resume_from_suspend(&mut self, now: u64) {
        if let Some(at) = self.suspend_started.take() {
            if !self.paused && self.screen == Screen::Game {
                self.shift_timers(now.saturating_sub(at));
            }
        }
    }

    /// Advance timers. `now` is in milliseconds from a monotonic clock.
    pub fn update(&mut self, now: u64) {
        self.now = now;
        if self.screen != Screen::Game || self.paused {
            return;
        }

        match self.phase.clone() {
            Phase::Roll { since } => {
                let current = self.game.current();
                if self.is_cpu[current] && now >= since + CPU_ROLL_DELAY {
                    self.start_roll(now);
                }
            }
            Phase::Rolling { since, .. } => {
                if now >= since + ROLL_ANIM_MS {
                    self.finish_roll(now);
                }
            }
            Phase::Choose { since } => {
                let current = self.game.current();
                let move_count = self.game.legal_moves().len();
                if move_count == 0 {
                    self.begin_settle(now, 500, SettleNext::EndTurn, SettleReason::NoMoves, None);
                } else if self.is_cpu[current] {
                    if now >= since + CPU_MOVE_DELAY {
                        if let Some(index) = choose_move(&self.game, self.difficulty, &mut self.rng) {
                            self.execute_move(index, now);
                        }
                    }
                } else if move_count == 1 && now >= since + HUMAN_SINGLE_MOVE_DELAY {
                    self.execute_move(0, now);
                }
            }
            Phase::Moving { since, duration_ms, extra, .. } => {
                if (now as f64) >= since as f64 + duration_ms as f64 {
                    self.finish_move(now, extra);
                }
            }
            Phase::Settle { until, next, .. } => {
                if now >= until {
                    match next {
                        SettleNext::EndTurn => {
                            self.game.end_turn();
                            self.phase = Phase::Roll { since: now };
                        }
                        SettleNext::GameOver => {
                            self.phase = Phase::GameOver { since: now };
                            self.init_confetti();
                        }
                    }
                }
            }
            Phase::GameOver { .. } | Phase::Idle => {}
        }
    }

    fn start_roll(&mut self, now: u64) {
        if !matches!(self.phase, Phase::Roll { .. }) {
            return;
        }
        let value = self.rng.roll_die();
        self.game.roll(value);
        self.phase = Phase::Rolling { since: now, face: value };
        self.toast = None;
        self.press = None;
    }

    fn finish_roll(&mut self, now: u64) {
        if self.game.is_triple_six() {
            self.begin_settle(
                now,
                1350,
                SettleNext::EndTurn,
                SettleReason::TripleSix,
                Some(("THREE SIXES - TURN LOST", GOLD)),
            );
        } else if self.game.legal_moves().is_empty() {
            self.begin_settle(
                now,
                1050,
                SettleNext::EndTurn,
                SettleReason::NoMoves,
                Some(("NO MOVES AVAILABLE", GOLD)),
            );
        } else {
            self.phase = Phase::Choose { since: now };
        }
    }

    fn begin_settle(
        &mut self,
        now: u64,
        wait_ms: u64,
        next: SettleNext,
        reason: SettleReason,
        toast: Option<(&str, Color)>,
    ) {
        self.phase = Phase::Settle { until: now + wait_ms, next, reason };
        if let Some((text, accent)) = toast {
            self.set_toast(text, accent, now, 1250);
        }
    }

    fn set_toast(&mut self, text: &str, accent: Color, now: u64, duration: u64) {
        self.toast = Some(Toast {
            text: text.to_string(),
            accent,
            start: now,
            duration,
        });
    }

    fn execute_move(&mut self, move_index: usize, now: u64) {
        let player = self.game.current();
        let Some(mv) = self.game.legal_moves().get(move_index).cloned() else {
            return;
        };
        let result = self.game.apply_move(move_index);

        let path: Vec<(f32, f32)> = result
            .path
            .iter()
            .map(|&progress| Game::token_grid_pos(player, mv.token, progress))
            .collect();
        let duration_ms = if mv.enters {
            300.0
        } else {
            95.0 * result.path.len() as f32 + 70.0
        };

        self.toast = None;
        if result.winner.is_none() {
            if !result.captures.is_empty() {
                self.set_toast("CAPTURED! EXTRA TURN", GOLD, now, 1300);
            } else if result.reached_home {
                self.set_toast("TOKEN HOME! EXTRA TURN", GOLD, now, 1300);
            } else if self.game.dice() == 6 {
                self.set_toast("SIX! ROLL AGAIN", GOLD, now, 1100);
            }
        }

        self.press = None;
        self.phase = Phase::Moving {
            token: mv.token,
            path,
            since: now,
            duration_ms,
            extra: result.extra_turn,
        };
    }

    fn finish_move(&mut self, now: u64, extra: bool) {
        if self.game.winner().is_some() {
            self.phase = Phase::Settle {
                until: now + 850,
                next: SettleNext::GameOver,
                reason: SettleReason::RoundOver,
            };
            self.toast = None;
        } else if extra {
            self.phase = Phase::Roll { since: now };
        } else {
            self.game.end_turn();
            self.phase = Phase::Roll { since: now };
        }
        self.press = None;
    }

    fn init_confetti(&mut self) {
        let palette = [
            GOLD,
            ORANGE,
            PLAYER_COLORS[0],
            PLAYER_COLORS[1],
            PLAYER_COLORS[2],
            PLAYER_COLORS[3],
            Color::hex(0xFF7BC8),
            Color::hex(0x6EE7F9),
            Color::hex(0xFFFFFF),
        ];
        self.confetti.clear();
        for _ in 0..84 {
            let color = palette[self.rng.range(palette.len())];
            self.confetti.push(Confetti {
                x: self.rng.next_f32() * LOGICAL_WIDTH,
                y0: self.rng.next_f32() * (self.h + 80.0),
                speed: 85.0 + self.rng.next_f32() * 135.0,
                amp: 8.0 + self.rng.next_f32() * 26.0,
                phase: self.rng.next_f32() * TAU,
                spin: (self.rng.next_f32() * 2.0 - 1.0) * 3.6,
                w: 7.0 + self.rng.next_f32() * 6.0,
                h: 4.5 + self.rng.next_f32() * 4.5,
                color,
            });
        }
    }

    /// Convert a logical point to a hit target, if any.
    pub fn hit_at(&self, x: f32, y: f32) -> Option<Hit> {
        match self.screen {
            Screen::Menu => {
                let ml = ui::menu_layout(self.h);
                if ml.cpu.contains(x, y) {
                    return Some(Hit::MenuCpu);
                }
                if ml.pass.contains(x, y) {
                    return Some(Hit::MenuPass);
                }
                for i in 0..3 {
                    if ml.segment(i).contains(x, y) {
                        return Some(Hit::MenuDifficulty(i));
                    }
                }
                None
            }
            Screen::Game => {
                if matches!(self.phase, Phase::GameOver { .. }) {
                    let ol = ui::game_over_layout(self.h);
                    if ol.primary.contains(x, y) {
                        return Some(Hit::GameOverAgain);
                    }
                    if ol.secondary.contains(x, y) {
                        return Some(Hit::GameOverMenu);
                    }
                    return None;
                }
                if self.paused {
                    let pl = ui::pause_layout(self.h);
                    if pl.resume.contains(x, y) {
                        return Some(Hit::PauseResume);
                    }
                    if pl.restart.contains(x, y) {
                        return Some(Hit::PauseRestart);
                    }
                    if pl.quit.contains(x, y) {
                        return Some(Hit::PauseQuit);
                    }
                    return None;
                }

                let gl = ui::game_layout(self.h);
                if gl.header_menu.contains(x, y) {
                    return Some(Hit::PauseOpen);
                }

                let current = self.game.current();
                if self.is_cpu[current] {
                    return None;
                }

                match self.phase {
                    Phase::Roll { .. } => {
                        // The whole control card is a generous roll target.
                        if gl.controls.contains(x, y) {
                            return Some(Hit::Roll);
                        }
                    }
                    Phase::Choose { .. } => {
                        let moves = self.game.legal_moves();
                        // Prefer directly tapping a glowing token.
                        let mut best: Option<(f32, usize)> = None;
                        for (index, mv) in moves.iter().enumerate() {
                            let progress = self.game.token(current, mv.token);
                            let (gx, gy) = Game::token_grid_pos(current, mv.token, progress);
                            let (sx, sy) = gl.grid_to_screen(gx, gy);
                            let d = (sx - x).hypot(sy - y);
                            if d <= 31.0 && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                                best = Some((d, index));
                            }
                        }
                        if let Some((_, index)) = best {
                            return Some(Hit::Token(index));
                        }
                        // Also allow tapping the marked destination square.
                        let mut best_dest: Option<(f32, usize)> = None;
                        for (index, mv) in moves.iter().enumerate() {
                            let (gx, gy) = Game::token_grid_pos(current, mv.token, mv.to);
                            let (sx, sy) = gl.grid_to_screen(gx, gy);
                            let d = (sx - x).hypot(sy - y);
                            if d <= 23.0 && best_dest.map(|(bd, _)| d < bd).unwrap_or(true) {
                                best_dest = Some((d, index));
                            }
                        }
                        if let Some((_, index)) = best_dest {
                            return Some(Hit::Token(index));
                        }
                    }
                    _ => {}
                }
                None
            }
        }
    }

    pub fn pointer_down(&mut self, x: f32, y: f32, now: u64) {
        self.update(now);
        if let Some(hit) = self.hit_at(x, y) {
            self.press = Some(Press { hit, since: now });
        } else {
            self.press = None;
        }
    }

    pub fn pointer_move(&mut self, x: f32, y: f32) {
        // Button presses are cancelled by dragging off the target; token presses
        // are kept forgivingly until release.
        if let Some(press) = self.press {
            let is_button = !matches!(press.hit, Hit::Token(_));
            if is_button && self.hit_at(x, y) != Some(press.hit) {
                self.press = None;
            }
        }
    }

    pub fn pointer_up(&mut self, x: f32, y: f32, now: u64) {
        let Some(press) = self.press.take() else {
            return;
        };
        self.update(now);
        let still_valid = match press.hit {
            Hit::Token(_) => {
                // Forgiving token taps: releasing near the original target works
                // even if the finger drifted by a few pixels.
                self.hit_at(x, y) == Some(press.hit)
            }
            _ => self.hit_at(x, y) == Some(press.hit),
        };
        if still_valid {
            self.activate(press.hit, now);
        }
    }

    pub fn pointer_cancel(&mut self) {
        self.press = None;
    }

    pub fn activate(&mut self, hit: Hit, now: u64) {
        self.now = now;
        match hit {
            Hit::MenuCpu => self.start_game(GameMode::Cpu, now),
            Hit::MenuPass => self.start_game(GameMode::PassPlay, now),
            Hit::MenuDifficulty(index) => {
                self.difficulty = Difficulty::from_index(index);
            }
            Hit::PauseOpen => self.pause(now),
            Hit::PauseResume => self.resume(now),
            Hit::PauseRestart => {
                let mode = self.mode;
                self.start_game(mode, now);
            }
            Hit::PauseQuit => self.to_menu(),
            Hit::Roll => {
                if self.screen == Screen::Game
                    && !self.paused
                    && matches!(self.phase, Phase::Roll { .. })
                    && !self.is_cpu[self.game.current()]
                {
                    self.start_roll(now);
                }
            }
            Hit::Token(index) => {
                if self.screen == Screen::Game
                    && !self.paused
                    && !self.is_cpu[self.game.current()]
                    && matches!(self.phase, Phase::Choose { .. })
                    && index < self.game.legal_moves().len()
                {
                    self.execute_move(index, now);
                }
            }
            Hit::GameOverAgain => {
                if self.screen == Screen::Game && matches!(self.phase, Phase::GameOver { .. }) {
                    let mode = self.mode;
                    self.start_game(mode, now);
                }
            }
            Hit::GameOverMenu => {
                if self.screen == Screen::Game && matches!(self.phase, Phase::GameOver { .. }) {
                    self.to_menu();
                }
            }
        }
    }

    /// Handle the Android back button. Returns true when consumed.
    pub fn handle_back(&mut self, now: u64) -> bool {
        if self.screen == Screen::Menu {
            return false;
        }
        if matches!(self.phase, Phase::GameOver { .. }) {
            self.to_menu();
        } else if self.paused {
            self.resume(now);
        } else {
            self.pause(now);
        }
        true
    }

    /// Accent colour for the active turn label.
    pub fn player_accent(&self, player: usize) -> Color {
        PLAYER_LIGHTS[player % 4]
    }

    /// Whether the current screen has time-driven visuals that need a steady
    /// stream of frames. Menus and modal overlays only redraw on input.
    pub fn is_animating(&self) -> bool {
        match self.screen {
            Screen::Menu => false,
            Screen::Game => {
                if self.paused {
                    false
                } else {
                    // Turn timers, the dice, hop animations, toasts, the pulsing
                    // active card and the victory confetti all animate.
                    !matches!(self.phase, Phase::Idle)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::FINISH;

    fn run_until_settled(app: &mut App, mut now: u64) -> u64 {
        for _ in 0..2000 {
            app.update(now);
            let busy = matches!(app.phase, Phase::Rolling { .. } | Phase::Choose { .. } | Phase::Moving { .. });
            if !busy && !app.paused {
                // If an AI is still waiting to roll, keep advancing.
                if let Phase::Roll { .. } = app.phase {
                    let cur = app.game.current();
                    if app.is_cpu[cur] {
                        now += 50;
                        continue;
                    }
                }
                return now;
            }
            now += 50;
        }
        now
    }

    #[test]
    fn cpu_game_finishes_and_has_a_winner() {
        let mut app = App::new(1600.0);
        app.rng = Rng::from_seed(12345);
        app.start_game(GameMode::Cpu, 0);

        // Let the AI drive every seat so the full loop can be exercised quickly.
        app.is_cpu = [true, true, true, true];
        let mut now = 0u64;
        for _ in 0..200_000 {
            app.update(now);
            if matches!(app.phase, Phase::GameOver { .. }) {
                break;
            }
            now += 50;
        }
        assert!(matches!(app.phase, Phase::GameOver { .. }), "phase = {:?}", app.phase);
        assert!(app.game.winner().is_some());
        assert_eq!(app.game.home_count(app.game.winner().unwrap()), 4);
        assert!(!app.confetti.is_empty());
    }

    #[test]
    fn human_roll_requires_a_tap_and_then_choose_requires_a_tap() {
        let mut app = App::new(1280.0);
        app.rng = Rng::from_seed(99);
        app.start_game(GameMode::PassPlay, 1_000);
        app.update(5_000);
        // No automatic roll for a human.
        assert!(matches!(app.phase, Phase::Roll { .. }));

        let ml = ui::game_layout(app.h);
        app.pointer_down(ml.controls.x + 30.0, ml.controls.y + 30.0, 5_100);
        app.pointer_up(ml.controls.x + 30.0, ml.controls.y + 30.0, 5_120);
        assert!(matches!(app.phase, Phase::Rolling { .. }));

        // Finish rolling. If no moves, the flow settles; otherwise it waits in Choose.
        app.update(5_900);
        match app.phase {
            Phase::Choose { .. } => {
                let before = app.game.tokens().clone();
                let moves = app.game.legal_moves().to_vec();
                let cur = app.game.current();
                let mv = &moves[0];
                let progress = app.game.token(cur, mv.token);
                let (gx, gy) = Game::token_grid_pos(cur, mv.token, progress);
                let (sx, sy) = ml.grid_to_screen(gx, gy);
                app.pointer_down(sx, sy, 6_000);
                app.pointer_up(sx, sy, 6_020);
                assert!(matches!(app.phase, Phase::Moving { .. }));
                assert_ne!(before, *app.game.tokens());
            }
            Phase::Settle { .. } => {}
            other => panic!("unexpected phase {other:?}"),
        }
    }

    #[test]
    fn pause_freezes_and_resumes_timers() {
        let mut app = App::new(1600.0);
        app.start_game(GameMode::PassPlay, 1_000);
        let since = match app.phase {
            Phase::Roll { since } => since,
            _ => unreachable!(),
        };
        app.pause(2_000);
        app.update(9_000);
        assert!(app.paused);
        app.resume(10_000);
        match app.phase {
            Phase::Roll { since: s } => assert_eq!(s, since + 8_000),
            _ => unreachable!(),
        }
    }

    #[test]
    fn winner_overlay_buttons_restart_and_exit() {
        let mut app = App::new(1600.0);
        app.start_game(GameMode::Cpu, 0);
        app.phase = Phase::GameOver { since: 100 };
        let ol = ui::game_over_layout(app.h);
        let (cx, cy) = (ol.primary.x + ol.primary.w * 0.5, ol.primary.y + ol.primary.h * 0.5);
        app.pointer_down(cx, cy, 200);
        app.pointer_up(cx, cy, 210);
        assert!(matches!(app.phase, Phase::Roll { .. }));
        app.phase = Phase::GameOver { since: 300 };
        let (cx, cy) = (ol.secondary.x + ol.secondary.w * 0.5, ol.secondary.y + ol.secondary.h * 0.5);
        app.pointer_down(cx, cy, 400);
        app.pointer_up(cx, cy, 410);
        assert_eq!(app.screen, Screen::Menu);
    }

    #[test]
    fn back_button_pauses_and_resumes() {
        let mut app = App::new(1600.0);
        assert!(!app.handle_back(0)); // menu lets the OS close the app
        app.start_game(GameMode::Cpu, 10);
        assert!(app.handle_back(20));
        assert!(app.paused);
        assert!(app.handle_back(30));
        assert!(!app.paused);
    }

    #[test]
    fn finishing_move_leads_to_confetti_and_game_over() {
        let mut app = App::new(1280.0);
        app.start_game(GameMode::PassPlay, 0);
        for t in 0..3 {
            app.game.debug_set_token(0, t, FINISH);
        }
        app.game.debug_set_token(0, 3, 55);
        app.phase = Phase::Choose { since: 0 };
        // Prepare a roll of 1 by directly rolling the engine; UI only needs the legal move.
        app.game.roll(1);
        app.phase = Phase::Choose { since: 0 };
        app.execute_move(0, 100);
        assert!(matches!(app.phase, Phase::Moving { .. }));
        assert!(app.game.winner().is_some());
        app.update(3_000);
        assert!(matches!(app.phase, Phase::Settle { next: SettleNext::GameOver, .. }));
        app.update(4_500);
        assert!(matches!(app.phase, Phase::GameOver { .. }));
    }
}
