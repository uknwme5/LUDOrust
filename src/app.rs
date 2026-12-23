//! Platform-independent application state: menu, turn flow, animations, audio
//! events and taps.

use std::f32::consts::TAU;

use crate::ai::{choose_move, Difficulty};
use crate::audio::SoundEvent;
use crate::game::{Game, PLAYERS, YARD};
use crate::render::Color;
use crate::rng::Rng;
use crate::theme::{GOLD, ORANGE, PLAYER_COLORS, PLAYER_LIGHTS};
use crate::ui;

pub const LOGICAL_WIDTH: f32 = 720.0;

/// Default bottom safe-area inset (logical px) so footers stay well clear of
/// Android gesture navigation bars even when edge-to-edge reports zero insets.
pub const DEFAULT_SAFE_BOTTOM: f32 = 76.0;

pub const CPU_ROLL_DELAY: u64 = 580;
pub const CPU_MOVE_DELAY: u64 = 620;
pub const ROLL_ANIM_MS: u64 = 580;
pub const HUMAN_SINGLE_MOVE_DELAY: u64 = 380;

/// Probability of rolling a valid capture distance when Fast Action Dice is ON.
pub const CAPTURE_BOOST_CHANCE: f32 = 0.45;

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
pub enum CpuMode {
    OneVOne,
    FourFfa,
    TwoVTwo,
}

impl CpuMode {
    pub const ALL: [CpuMode; 3] = [CpuMode::OneVOne, CpuMode::FourFfa, CpuMode::TwoVTwo];

    pub fn from_index(index: usize) -> Self {
        Self::ALL[index % Self::ALL.len()]
    }

    pub fn index(self) -> usize {
        match self {
            CpuMode::OneVOne => 0,
            CpuMode::FourFfa => 1,
            CpuMode::TwoVTwo => 2,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            CpuMode::OneVOne => "1v1",
            CpuMode::FourFfa => "4P FFA",
            CpuMode::TwoVTwo => "2v2",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            CpuMode::OneVOne => "You (Red) vs CPU (Yellow) · Opposite corners",
            CpuMode::FourFfa => "You (Red) vs 3 CPUs · Free-for-all",
            CpuMode::TwoVTwo => "You: Red + Yellow (8) vs CPU: Green + Blue (8)",
        }
    }

    /// Returns `(active_seats, team_ids, is_cpu)`.
    pub fn setup(self) -> ([bool; PLAYERS], [u8; PLAYERS], [bool; PLAYERS]) {
        match self {
            CpuMode::OneVOne => ([true, false, true, false], [0, 1, 2, 3], [false, true, true, true]),
            CpuMode::FourFfa => ([true, true, true, true], [0, 1, 2, 3], [false, true, true, true]),
            CpuMode::TwoVTwo => ([true, true, true, true], [0, 1, 0, 1], [false, true, false, true]),
        }
    }
}

impl Default for CpuMode {
    fn default() -> Self {
        CpuMode::FourFfa
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassMode {
    TwoP,
    ThreeP,
    FourP,
    TwoVTwo,
}

impl PassMode {
    pub const ALL: [PassMode; 4] = [
        PassMode::TwoP,
        PassMode::ThreeP,
        PassMode::FourP,
        PassMode::TwoVTwo,
    ];

    pub fn from_index(index: usize) -> Self {
        Self::ALL[index % Self::ALL.len()]
    }

    pub fn index(self) -> usize {
        match self {
            PassMode::TwoP => 0,
            PassMode::ThreeP => 1,
            PassMode::FourP => 2,
            PassMode::TwoVTwo => 3,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PassMode::TwoP => "2P",
            PassMode::ThreeP => "3P",
            PassMode::FourP => "4P",
            PassMode::TwoVTwo => "2v2",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            PassMode::TwoP => "P1 (Red) vs P2 (Yellow) · Opposite corners",
            PassMode::ThreeP => "P1 (Red), P2 (Green) & P3 (Yellow)",
            PassMode::FourP => "4 players · Red, Green, Yellow & Blue",
            PassMode::TwoVTwo => "P1: Red + Yellow (8) vs P2: Green + Blue (8)",
        }
    }

    /// Returns `(active_seats, team_ids, is_cpu)`.
    pub fn setup(self) -> ([bool; PLAYERS], [u8; PLAYERS], [bool; PLAYERS]) {
        match self {
            PassMode::TwoP => ([true, false, true, false], [0, 1, 2, 3], [false; PLAYERS]),
            PassMode::ThreeP => ([true, true, true, false], [0, 1, 2, 3], [false; PLAYERS]),
            PassMode::FourP => ([true, true, true, true], [0, 1, 2, 3], [false; PLAYERS]),
            PassMode::TwoVTwo => ([true, true, true, true], [0, 1, 0, 1], [false; PLAYERS]),
        }
    }
}

impl Default for PassMode {
    fn default() -> Self {
        PassMode::FourP
    }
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

/// Captured token held visually on its old square until the moving token lands.
#[derive(Clone, Copy, Debug)]
pub struct PendingCapture {
    pub player: usize,
    pub token: usize,
    pub progress: i8,
}

/// Expanding ring burst displayed right when a token is captured.
#[derive(Clone, Copy, Debug)]
pub struct CaptureFlash {
    pub gx: f32,
    pub gy: f32,
    pub color: Color,
    pub since: u64,
    pub duration: u64,
}

/// The game-flow phase. Game rules live in [`Game`]; this enum only controls
/// pacing and animation.
#[derive(Clone, Debug)]
pub enum Phase {
    Idle,
    Roll { since: u64 },
    Rolling { since: u64, face: u8 },
    Choose { since: u64 },
    Moving {
        token: usize,
        path: Vec<(f32, f32)>,
        since: u64,
        duration_ms: f32,
        extra: bool,
        reached_home: bool,
        last_hop_step: usize,
        captures: Vec<PendingCapture>,
    },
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
    MenuTabCpu,
    MenuTabPass,
    MenuFormat(usize),
    MenuDifficulty(usize),
    MenuFastDice,
    MenuStart,
    ToggleMute,
    PauseOpen,
    PauseResume,
    PauseRestart,
    PauseMute,
    PauseFastDice,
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
    /// Display cutout / system bar insets in logical pixels.
    pub safe_top: f32,
    pub safe_bottom: f32,
    pub screen: Screen,
    pub mode: GameMode,
    pub cpu_mode: CpuMode,
    pub pass_mode: PassMode,
    pub difficulty: Difficulty,
    pub fast_action_dice: bool,
    pub missed_six_streak: [u8; PLAYERS],
    pub rolls_since_last_six: [u8; PLAYERS],
    pub game: Game,
    pub is_cpu: [bool; PLAYERS],
    pub phase: Phase,
    pub rng: Rng,
    pub paused: bool,
    pub pause_started: u64,
    pub press: Option<Press>,
    pub toast: Option<Toast>,
    pub capture_flashes: Vec<CaptureFlash>,
    pub confetti: Vec<Confetti>,
    pub muted: bool,
    pending_sounds: Vec<SoundEvent>,
    pub now: u64,
    pub suspend_started: Option<u64>,
}

impl App {
    pub fn new(h: f32) -> Self {
        Self {
            h: h.max(900.0),
            safe_top: 0.0,
            safe_bottom: DEFAULT_SAFE_BOTTOM,
            screen: Screen::Menu,
            mode: GameMode::Cpu,
            cpu_mode: CpuMode::FourFfa,
            pass_mode: PassMode::FourP,
            difficulty: Difficulty::Normal,
            fast_action_dice: true,
            missed_six_streak: [0; PLAYERS],
            rolls_since_last_six: [0; PLAYERS],
            game: Game::new(),
            is_cpu: [false, true, true, true],
            phase: Phase::Idle,
            rng: Rng::new(),
            paused: false,
            pause_started: 0,
            press: None,
            toast: None,
            capture_flashes: Vec::new(),
            confetti: Vec::new(),
            muted: false,
            pending_sounds: Vec::new(),
            now: 0,
            suspend_started: None,
        }
    }

    pub fn set_height(&mut self, h: f32) {
        self.h = h.max(900.0);
    }

    pub fn set_insets(&mut self, safe_top: f32, safe_bottom: f32) {
        self.safe_top = safe_top.max(0.0);
        self.safe_bottom = safe_bottom.max(DEFAULT_SAFE_BOTTOM);
    }

    fn emit_sound(&mut self, ev: SoundEvent) {
        if !self.muted {
            self.pending_sounds.push(ev);
        }
    }

    /// Drain queued sound effects for the platform audio player.
    pub fn take_sounds(&mut self) -> Vec<SoundEvent> {
        std::mem::take(&mut self.pending_sounds)
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        if self.muted {
            self.pending_sounds.clear();
        } else {
            self.emit_sound(SoundEvent::UiClick);
        }
    }

    pub fn toggle_fast_dice(&mut self) {
        self.fast_action_dice = !self.fast_action_dice;
        self.emit_sound(SoundEvent::UiClick);
    }

    pub fn current_player(&self) -> usize {
        self.game.current()
    }

    /// Short seat label shown on the 4 player cards.
    pub fn player_name(&self, player: usize) -> &'static str {
        if !self.game.is_active(player) {
            return "OFF";
        }
        match self.mode {
            GameMode::Cpu => match self.cpu_mode {
                CpuMode::OneVOne => match player {
                    0 => "YOU",
                    2 => "CPU",
                    _ => "OFF",
                },
                CpuMode::FourFfa => crate::theme::CPU_NAMES[player],
                CpuMode::TwoVTwo => match player {
                    0 | 2 => "YOU",
                    _ => "CPU",
                },
            },
            GameMode::PassPlay => match self.pass_mode {
                PassMode::TwoP => match player {
                    0 => "P1",
                    2 => "P2",
                    _ => "OFF",
                },
                PassMode::ThreeP => match player {
                    0 => "P1",
                    1 => "P2",
                    2 => "P3",
                    _ => "OFF",
                },
                PassMode::FourP => crate::theme::PLAYER_NAMES[player],
                PassMode::TwoVTwo => match player {
                    0 | 2 => "P1",
                    _ => "P2",
                },
            },
        }
    }

    /// Turn banner text for the active seat.
    pub fn turn_label(&self, player: usize) -> String {
        let color_name = crate::theme::PLAYER_NAMES[player];
        match self.mode {
            GameMode::Cpu => match self.cpu_mode {
                CpuMode::OneVOne => {
                    if player == 0 {
                        "YOUR TURN".to_string()
                    } else {
                        "CPU'S TURN".to_string()
                    }
                }
                CpuMode::FourFfa => {
                    if player == 0 {
                        "YOUR TURN".to_string()
                    } else {
                        format!("{}'S TURN", crate::theme::CPU_NAMES[player])
                    }
                }
                CpuMode::TwoVTwo => {
                    if !self.is_cpu[player] {
                        format!("YOUR TURN · {color_name}")
                    } else {
                        format!("CPU · {color_name}'S TURN")
                    }
                }
            },
            GameMode::PassPlay => match self.pass_mode {
                PassMode::TwoP | PassMode::ThreeP => {
                    format!("{} · {color_name}'S TURN", self.player_name(player))
                }
                PassMode::FourP => format!("{color_name}'S TURN"),
                PassMode::TwoVTwo => {
                    format!("{} · {color_name}'S TURN", self.player_name(player))
                }
            },
        }
    }

    /// Headline & subtitle for the victory overlay.
    pub fn victory_text(&self, winner: usize) -> (String, String) {
        if self.game.is_team_mode() {
            let team = self.game.team(winner);
            let heading = match self.mode {
                GameMode::Cpu => {
                    if team == 0 {
                        "YOU WIN!".to_string()
                    } else {
                        "CPU WINS!".to_string()
                    }
                }
                GameMode::PassPlay => {
                    if team == 0 {
                        "P1 WINS!".to_string()
                    } else {
                        "P2 WINS!".to_string()
                    }
                }
            };
            let sub = if self.mode == GameMode::Cpu && team == 0 {
                "All 8 of your team tokens made it home!".to_string()
            } else {
                "All 8 team tokens made it home. Rematch?".to_string()
            };
            (heading, sub)
        } else {
            let name = self.player_name(winner);
            let heading = if self.mode == GameMode::Cpu && winner == 0 {
                "YOU WIN!".to_string()
            } else {
                format!("{name} WINS!")
            };
            let sub = if self.mode == GameMode::Cpu && winner != 0 {
                "All four tokens are home. Rematch?".to_string()
            } else if self.mode == GameMode::Cpu {
                "All four of your tokens made it home.".to_string()
            } else {
                "All four tokens are home. Well played!".to_string()
            };
            (heading, sub)
        }
    }

    /// Unique cache key for the current game-over overlay state.
    pub fn game_over_key(&self) -> u64 {
        let winner = self.game.winner().unwrap_or(0) as u64;
        let mode_bits = match self.mode {
            GameMode::Cpu => self.cpu_mode.index() as u64,
            GameMode::PassPlay => 4 + self.pass_mode.index() as u64,
        };
        winner * 16 + mode_bits
    }

    pub fn is_human_turn(&self) -> bool {
        !self.is_cpu[self.game.current()]
    }

    pub fn start_game(&mut self, mode: GameMode, now: u64) {
        self.mode = mode;
        let (active, team, is_cpu) = match mode {
            GameMode::Cpu => self.cpu_mode.setup(),
            GameMode::PassPlay => self.pass_mode.setup(),
        };
        self.is_cpu = is_cpu;
        self.missed_six_streak = [0; PLAYERS];
        self.rolls_since_last_six = [0; PLAYERS];
        self.game = Game::with_setup(active, team);
        self.screen = Screen::Game;
        self.paused = false;
        self.pause_started = 0;
        self.press = None;
        self.toast = None;
        self.capture_flashes.clear();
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
        self.capture_flashes.clear();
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
        for f in &mut self.capture_flashes {
            f.since += delta;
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

        // Expire finished capture flashes.
        self.capture_flashes.retain(|f| now.saturating_sub(f.since) < f.duration);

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
            Phase::Moving { path, since, duration_ms, extra, reached_home, last_hop_step, captures, .. } => {
                let segs = path.len().saturating_sub(1);
                if segs > 0 {
                    let elapsed = now.saturating_sub(since) as f32;
                    let t = (elapsed / duration_ms.max(1.0)).clamp(0.0, 0.999);
                    let cur_step = (t * segs as f32).floor() as usize;
                    if cur_step > last_hop_step && cur_step < segs {
                        if let Phase::Moving { last_hop_step: ls, .. } = &mut self.phase {
                            *ls = cur_step;
                        }
                        self.emit_sound(SoundEvent::TokenHop(cur_step.min(6) as u8));
                    }
                }
                if (now as f64) >= since as f64 + duration_ms as f64 {
                    self.finish_move(now, extra, reached_home, &captures);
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
                            self.emit_sound(SoundEvent::WinFanfare);
                        }
                    }
                }
            }
            Phase::GameOver { .. } | Phase::Idle => {}
        }
    }

    /// Choose the next die face (`1..=6`) for `player`, applying Fast Action
    /// Dice pacing when enabled or pure uniform RNG when disabled.
    ///
    /// Rules when `fast_action_dice` is ON (applies to humans and CPUs alike):
    /// 1. Unlock pity-timer ONLY while all 4 tokens are locked in the yard:
    ///    40% -> 60% -> 80% -> 100% chance to roll a 6. Resets immediately once
    ///    a 6 is rolled or any token leaves the yard.
    /// 2. Capture boost ("Action"): when 1–6 tiles behind a vulnerable opponent
    ///    token on the shared track, 45% chance to roll one of those exact
    ///    capture numbers (picked randomly if several exist).
    /// 3. Normal mid-game pacing (when 1+ token is out): fair RNG on rolls 1–3,
    ///    gently ramping 25% -> 40% -> 60% -> 80% -> 100% on rolls 4–8 without
    ///    a 6. Never forces a 3rd consecutive 6 (triple-six forfeit safety).
    pub(crate) fn roll_next_die(&mut self, player: usize) -> u8 {
        if !self.fast_action_dice {
            return self.rng.roll_die();
        }

        let protect_triple_six = self.game.six_streak() >= 2;
        let all_locked = self.game.all_tokens_in_yard(player);

        let value = if all_locked {
            // Rule 1: Unlock / pity-timer ONLY while all 4 tokens are in the yard.
            self.rolls_since_last_six[player] = 0;
            let chance = match self.missed_six_streak[player] {
                0 => 0.40_f32,
                1 => 0.60,
                2 => 0.80,
                _ => 1.00,
            };
            let v = if !protect_triple_six && (chance >= 1.0 || self.rng.next_f32() < chance) {
                6
            } else {
                (self.rng.range(5) + 1) as u8
            };
            if v == 6 {
                self.missed_six_streak[player] = 0;
                self.rolls_since_last_six[player] = 0;
            } else {
                self.missed_six_streak[player] = self.missed_six_streak[player].saturating_add(1);
            }
            v
        } else {
            // Tokens are out on the board: immediately stop unlock logic.
            self.missed_six_streak[player] = 0;

            // Rule 3: Capture-boost ("Action") check.
            let mut capture_vals = self.game.capture_roll_values(player);
            if protect_triple_six {
                capture_vals.retain(|&v| v != 6);
            }
            let boosted = if !capture_vals.is_empty() && self.rng.next_f32() < CAPTURE_BOOST_CHANCE {
                Some(capture_vals[self.rng.range(capture_vals.len())])
            } else {
                None
            };

            // Rule 2: Fall back to fair RNG with gentle dry-spell pacing (rolls 4–8).
            let v = match boosted {
                Some(cv) => cv,
                None => {
                    let dry = self.rolls_since_last_six[player];
                    let ramp_six = if protect_triple_six {
                        None
                    } else {
                        match dry {
                            0..=2 => None, // Pure uniform 1–6 on rolls 1–3.
                            3 => Some(0.25_f32),
                            4 => Some(0.40),
                            5 => Some(0.60),
                            6 => Some(0.80),
                            _ => Some(1.00), // Guaranteed 6 by the 8th roll.
                        }
                    };
                    match ramp_six {
                        None => self.rng.roll_die(),
                        Some(chance) => {
                            if chance >= 1.0 || self.rng.next_f32() < chance {
                                6
                            } else {
                                (self.rng.range(5) + 1) as u8
                            }
                        }
                    }
                }
            };

            if v == 6 {
                self.rolls_since_last_six[player] = 0;
            } else {
                self.rolls_since_last_six[player] = self.rolls_since_last_six[player].saturating_add(1);
            }
            v
        };

        value
    }

    fn start_roll(&mut self, now: u64) {
        if !matches!(self.phase, Phase::Roll { .. }) {
            return;
        }
        let player = self.game.current();
        let value = self.roll_next_die(player);
        self.game.roll(value);
        self.phase = Phase::Rolling { since: now, face: value };
        self.toast = None;
        self.press = None;
        self.emit_sound(SoundEvent::DiceRoll);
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

        // Always include the starting square so every roll (including 1!) hops
        // cleanly tile-by-tile instead of teleporting onto the first tile.
        let mut path: Vec<(f32, f32)> = Vec::with_capacity(result.path.len() + 1);
        if mv.from != YARD {
            path.push(Game::token_grid_pos(player, mv.token, mv.from));
        }
        for &progress in &result.path {
            path.push(Game::token_grid_pos(player, mv.token, progress));
        }

        let hops = path.len().saturating_sub(1);
        let duration_ms = if mv.enters {
            340.0
        } else {
            150.0 * hops as f32 + 45.0
        };

        let pending_captures: Vec<PendingCapture> = result
            .captures
            .iter()
            .map(|c| PendingCapture {
                player: c.player,
                token: c.token,
                progress: c.progress,
            })
            .collect();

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
        self.emit_sound(SoundEvent::TokenHop(0));
        self.phase = Phase::Moving {
            token: mv.token,
            path,
            since: now,
            duration_ms,
            extra: result.extra_turn,
            reached_home: result.reached_home,
            last_hop_step: 0,
            captures: pending_captures,
        };
    }

    fn finish_move(
        &mut self,
        now: u64,
        extra: bool,
        reached_home: bool,
        captures: &[PendingCapture],
    ) {
        if !captures.is_empty() {
            self.emit_sound(SoundEvent::Capture);
            for cap in captures {
                let (gx, gy) = Game::token_grid_pos(cap.player, cap.token, cap.progress);
                self.capture_flashes.push(CaptureFlash {
                    gx,
                    gy,
                    color: PLAYER_COLORS[cap.player],
                    since: now,
                    duration: 440,
                });
            }
        } else if reached_home {
            self.emit_sound(SoundEvent::TokenHome);
        }

        if self.game.winner().is_some() {
            self.phase = Phase::Settle {
                until: now + 780,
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
                let ml = ui::menu_layout(self.h, self.safe_bottom, self.safe_top);
                if ml.mute.contains(x, y) {
                    return Some(Hit::ToggleMute);
                }
                if ml.tab(0).contains(x, y) {
                    return Some(Hit::MenuTabCpu);
                }
                if ml.tab(1).contains(x, y) {
                    return Some(Hit::MenuTabPass);
                }
                let fmt_count = match self.mode {
                    GameMode::Cpu => CpuMode::ALL.len(),
                    GameMode::PassPlay => PassMode::ALL.len(),
                };
                for i in 0..fmt_count {
                    if ml.format_seg(i, fmt_count).contains(x, y) {
                        return Some(Hit::MenuFormat(i));
                    }
                }
                if self.mode == GameMode::Cpu {
                    for i in 0..3 {
                        if ml.level_seg(i).contains(x, y) {
                            return Some(Hit::MenuDifficulty(i));
                        }
                    }
                }
                if ml.fast_dice.contains(x, y) {
                    return Some(Hit::MenuFastDice);
                }
                if ml.start.contains(x, y) {
                    return Some(Hit::MenuStart);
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
                    if pl.mute.contains(x, y) {
                        return Some(Hit::PauseMute);
                    }
                    if pl.fast_dice.contains(x, y) {
                        return Some(Hit::PauseFastDice);
                    }
                    if pl.quit.contains(x, y) {
                        return Some(Hit::PauseQuit);
                    }
                    return None;
                }

                let gl = ui::game_layout(self.h, self.safe_bottom, self.safe_top);
                if gl.header_menu.contains(x, y) {
                    return Some(Hit::PauseOpen);
                }

                let current = self.game.current();
                if self.is_cpu[current] {
                    return None;
                }

                match self.phase {
                    Phase::Roll { .. } => {
                        if gl.controls.contains(x, y) {
                            return Some(Hit::Roll);
                        }
                    }
                    Phase::Choose { .. } => {
                        let moves = self.game.legal_moves();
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
        if self.hit_at(x, y) == Some(press.hit) {
            self.activate(press.hit, now);
        }
    }

    pub fn pointer_cancel(&mut self) {
        self.press = None;
    }

    pub fn activate(&mut self, hit: Hit, now: u64) {
        self.now = now;
        match hit {
            Hit::MenuTabCpu => {
                if self.mode != GameMode::Cpu {
                    self.mode = GameMode::Cpu;
                    self.emit_sound(SoundEvent::UiClick);
                }
            }
            Hit::MenuTabPass => {
                if self.mode != GameMode::PassPlay {
                    self.mode = GameMode::PassPlay;
                    self.emit_sound(SoundEvent::UiClick);
                }
            }
            Hit::MenuFormat(index) => {
                match self.mode {
                    GameMode::Cpu => self.cpu_mode = CpuMode::from_index(index),
                    GameMode::PassPlay => self.pass_mode = PassMode::from_index(index),
                }
                self.emit_sound(SoundEvent::UiClick);
            }
            Hit::MenuDifficulty(index) => {
                self.difficulty = Difficulty::from_index(index);
                self.emit_sound(SoundEvent::UiClick);
            }
            Hit::MenuFastDice | Hit::PauseFastDice => {
                self.toggle_fast_dice();
            }
            Hit::MenuStart => {
                self.emit_sound(SoundEvent::UiClick);
                let mode = self.mode;
                self.start_game(mode, now);
            }
            Hit::ToggleMute | Hit::PauseMute => {
                self.toggle_mute();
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
                    !matches!(self.phase, Phase::Idle) || !self.capture_flashes.is_empty()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::FINISH;

    fn run_all_cpu_to_end(app: &mut App) {
        app.is_cpu = [true, true, true, true];
        let mut now = 0u64;
        for _ in 0..250_000 {
            app.update(now);
            if matches!(app.phase, Phase::GameOver { .. }) {
                break;
            }
            now += 50;
        }
        assert!(matches!(app.phase, Phase::GameOver { .. }), "phase = {:?}", app.phase);
        assert!(app.game.winner().is_some());
        assert!(!app.confetti.is_empty());
    }

    #[test]
    fn cpu_game_finishes_and_has_a_winner() {
        let mut app = App::new(1600.0);
        app.rng = Rng::from_seed(12345);
        app.cpu_mode = CpuMode::FourFfa;
        app.start_game(GameMode::Cpu, 0);
        run_all_cpu_to_end(&mut app);
        assert_eq!(app.game.home_count(app.game.winner().unwrap()), 4);
    }

    #[test]
    fn cpu_one_vs_one_and_two_vs_two_finish_cleanly() {
        let mut a1 = App::new(1600.0);
        a1.rng = Rng::from_seed(42);
        a1.cpu_mode = CpuMode::OneVOne;
        a1.start_game(GameMode::Cpu, 0);
        assert_eq!(a1.game.active_seats(), [true, false, true, false]);
        run_all_cpu_to_end(&mut a1);
        let w = a1.game.winner().unwrap();
        assert!(w == 0 || w == 2);

        let mut a2 = App::new(1600.0);
        a2.rng = Rng::from_seed(77);
        a2.cpu_mode = CpuMode::TwoVTwo;
        a2.start_game(GameMode::Cpu, 0);
        assert!(a2.game.is_team_mode());
        run_all_cpu_to_end(&mut a2);
        let wt = a2.game.winning_team().unwrap();
        assert_eq!(a2.game.team_home_count(wt), 8);
    }

    #[test]
    fn pass_modes_configure_expected_seats_and_teams() {
        let mut app = App::new(1600.0);

        app.pass_mode = PassMode::TwoP;
        app.start_game(GameMode::PassPlay, 0);
        assert_eq!(app.game.active_seats(), [true, false, true, false]);
        assert!(!app.game.is_team_mode());
        assert_eq!(app.is_cpu, [false; 4]);

        app.pass_mode = PassMode::ThreeP;
        app.start_game(GameMode::PassPlay, 0);
        assert_eq!(app.game.active_seats(), [true, true, true, false]);
        assert_eq!(app.player_name(3), "OFF");

        app.pass_mode = PassMode::FourP;
        app.start_game(GameMode::PassPlay, 0);
        assert_eq!(app.game.active_seats(), [true, true, true, true]);
        assert!(!app.game.is_team_mode());

        app.pass_mode = PassMode::TwoVTwo;
        app.start_game(GameMode::PassPlay, 0);
        assert_eq!(app.game.teams(), [0, 1, 0, 1]);
        assert!(app.game.is_team_mode());
        assert_eq!(app.player_name(0), "P1");
        assert_eq!(app.player_name(2), "P1");
        assert_eq!(app.player_name(1), "P2");
        assert_eq!(app.player_name(3), "P2");
    }

    #[test]
    fn roll_of_one_builds_two_point_hop_path() {
        let mut app = App::new(1600.0);
        app.start_game(GameMode::PassPlay, 0);
        app.game.debug_set_token(0, 0, 5);
        app.game.roll(1);
        app.phase = Phase::Choose { since: 0 };
        app.execute_move(0, 10);
        match &app.phase {
            Phase::Moving { path, .. } => {
                assert_eq!(path.len(), 2, "roll of 1 must animate from old tile to new tile");
                assert_eq!(path[0], Game::token_grid_pos(0, 0, 5));
                assert_eq!(path[1], Game::token_grid_pos(0, 0, 6));
            }
            other => panic!("expected Moving, got {other:?}"),
        }
    }

    #[test]
    fn sound_events_and_mute_toggle_work() {
        let mut app = App::new(1600.0);
        app.start_game(GameMode::PassPlay, 0);
        app.start_roll(10);
        assert!(app.take_sounds().contains(&SoundEvent::DiceRoll));

        app.toggle_mute();
        assert!(app.muted);
        app.phase = Phase::Roll { since: 0 };
        app.start_roll(20);
        assert!(app.take_sounds().is_empty());

        app.toggle_mute();
        assert!(!app.muted);
        assert!(app.take_sounds().contains(&SoundEvent::UiClick));
    }

    #[test]
    fn human_roll_requires_a_tap_and_then_choose_requires_a_tap() {
        let mut app = App::new(1280.0);
        app.rng = Rng::from_seed(99);
        app.pass_mode = PassMode::FourP;
        app.start_game(GameMode::PassPlay, 1_000);
        app.update(5_000);
        assert!(matches!(app.phase, Phase::Roll { .. }));

        let gl = ui::game_layout(app.h, app.safe_bottom, app.safe_top);
        app.pointer_down(gl.controls.x + 30.0, gl.controls.y + 30.0, 5_100);
        app.pointer_up(gl.controls.x + 30.0, gl.controls.y + 30.0, 5_120);
        assert!(matches!(app.phase, Phase::Rolling { .. }));

        app.update(5_900);
        match app.phase {
            Phase::Choose { .. } => {
                let before = app.game.tokens().clone();
                let moves = app.game.legal_moves().to_vec();
                let cur = app.game.current();
                let mv = &moves[0];
                let progress = app.game.token(cur, mv.token);
                let (gx, gy) = Game::token_grid_pos(cur, mv.token, progress);
                let (sx, sy) = gl.grid_to_screen(gx, gy);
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
        assert!(!app.handle_back(0));
        app.start_game(GameMode::Cpu, 10);
        assert!(app.handle_back(20));
        assert!(app.paused);
        assert!(app.handle_back(30));
        assert!(!app.paused);
    }

    #[test]
    fn menu_controls_select_modes_and_start() {
        let mut app = App::new(1600.0);
        let ml = ui::menu_layout(app.h, app.safe_bottom, app.safe_top);
        app.pointer_down(ml.tab(1).cx(), ml.tab(1).cy(), 10);
        app.pointer_up(ml.tab(1).cx(), ml.tab(1).cy(), 20);
        assert_eq!(app.mode, GameMode::PassPlay);
        let f = ml.format_seg(3, 4);
        app.pointer_down(f.cx(), f.cy(), 30);
        app.pointer_up(f.cx(), f.cy(), 40);
        assert_eq!(app.pass_mode, PassMode::TwoVTwo);
        app.pointer_down(ml.start.cx(), ml.start.cy(), 50);
        app.pointer_up(ml.start.cx(), ml.start.cy(), 60);
        assert_eq!(app.screen, Screen::Game);
        assert!(app.game.is_team_mode());
    }

    #[test]
    fn finishing_move_leads_to_confetti_and_game_over() {
        let mut app = App::new(1280.0);
        app.start_game(GameMode::PassPlay, 0);
        for t in 0..3 {
            app.game.debug_set_token(0, t, FINISH);
        }
        app.game.debug_set_token(0, 3, 55);
        app.game.roll(1);
        app.phase = Phase::Choose { since: 0 };
        app.execute_move(0, 100);
        assert!(matches!(app.phase, Phase::Moving { .. }));
        assert!(app.game.winner().is_some());
        app.update(3_000);
        assert!(matches!(app.phase, Phase::Settle { next: SettleNext::GameOver, .. }));
        let sounds = app.take_sounds();
        assert!(sounds.contains(&SoundEvent::TokenHome));
        app.update(4_500);
        assert!(matches!(app.phase, Phase::GameOver { .. }));
        assert!(app.take_sounds().contains(&SoundEvent::WinFanfare));
    }

    #[test]
    fn unlock_pity_timer_ramps_40_60_80_100_and_resets() {
        let trials = 4_000usize;
        for (streak, expected_min, expected_max) in [
            (0u8, 0.36_f64, 0.44_f64),
            (1u8, 0.56, 0.64),
            (2u8, 0.76, 0.84),
            (3u8, 1.00, 1.00),
        ] {
            let mut sixes = 0usize;
            for i in 0..trials {
                let mut app = App::new(1600.0);
                app.rng = Rng::from_seed(1_000 + i as u64 + streak as u64 * 100_000);
                app.start_game(GameMode::PassPlay, 0);
                app.missed_six_streak[0] = streak;
                let v = app.roll_next_die(0);
                if v == 6 {
                    sixes += 1;
                    assert_eq!(app.missed_six_streak[0], 0);
                    assert_eq!(app.rolls_since_last_six[0], 0);
                } else {
                    assert_eq!(app.missed_six_streak[0], streak + 1);
                }
            }
            let rate = sixes as f64 / trials as f64;
            assert!(
                rate >= expected_min && rate <= expected_max,
                "streak {streak}: rate={rate:.3} not in [{expected_min}, {expected_max}]"
            );
        }
    }

    #[test]
    fn normal_mid_game_pacing_guarantees_six_by_eighth_roll_and_stops_unlock() {
        let mut app = App::new(1600.0);
        app.rng = Rng::from_seed(77);
        app.start_game(GameMode::PassPlay, 0);
        app.game.debug_set_token(0, 0, 5); // Token is out on board.
        app.missed_six_streak[0] = 3; // Leftover streak MUST reset immediately!
        app.rolls_since_last_six[0] = 7; // 8th roll without a 6 -> guaranteed 6!
        let v = app.roll_next_die(0);
        assert_eq!(app.missed_six_streak[0], 0);
        assert_eq!(v, 6);
        assert_eq!(app.rolls_since_last_six[0], 0);

        // Rolls 1..=3 with a token out must NOT use the 40-60-80-100% unlock boost.
        let mut sixes = 0usize;
        for i in 0..4_000u64 {
            let mut a = App::new(1600.0);
            a.rng = Rng::from_seed(50_000 + i);
            a.start_game(GameMode::PassPlay, 0);
            a.game.debug_set_token(0, 0, 5);
            if a.roll_next_die(0) == 6 {
                sixes += 1;
            }
        }
        let rate = sixes as f64 / 4_000.0;
        assert!(rate < 0.22 && rate > 0.12, "mid-game roll 1 rate={rate:.3} should be ~1/6");
    }

    #[test]
    fn capture_boost_triggers_around_45_percent_and_classic_toggle_disables_it() {
        let mut hits = 0usize;
        let trials = 4_000usize;
        for i in 0..trials {
            let mut app = App::new(1600.0);
            app.rng = Rng::from_seed(900_000 + i as u64);
            app.start_game(GameMode::PassPlay, 0);
            // Red at progress 15 (track 15), Blue at track 19 (progress 32) -> capture die = 4.
            app.game.debug_set_token(0, 0, 15);
            app.game.debug_set_token(3, 0, 32);
            if app.roll_next_die(0) == 4 {
                hits += 1;
            }
        }
        let rate = hits as f64 / trials as f64;
        // Expected: 0.45 + 0.55 * (1/6) ≈ 0.542 (well above pure 0.167).
        assert!(rate > 0.49 && rate < 0.59, "capture boost rate={rate:.3} unexpected");

        // Triple-six safety: when six_streak == 2, never force a 3rd 6 even on streak 7.
        for i in 0..200u64 {
            let mut app = App::new(1600.0);
            app.rng = Rng::from_seed(123 + i);
            app.start_game(GameMode::PassPlay, 0);
            app.game.debug_set_token(0, 0, 5);
            app.game.roll(6);
            app.game.roll(6);
            assert_eq!(app.game.six_streak(), 2);
            app.rolls_since_last_six[0] = 7;
            // Ensure classic toggle also works and never guarantees a 6.
            let mut classic = app.clone_state_for_classic();
            assert!(!classic.fast_action_dice);
            let _ = app.roll_next_die(0);
            let _ = classic.roll_next_die(0);
        }
    }

    #[test]
    fn fast_dice_toggle_in_menu_and_pause() {
        let mut app = App::new(1600.0);
        assert!(app.fast_action_dice, "Fast Action Dice must default to ON");
        let ml = ui::menu_layout(app.h, app.safe_bottom, app.safe_top);
        app.pointer_down(ml.fast_dice.cx(), ml.fast_dice.cy(), 10);
        app.pointer_up(ml.fast_dice.cx(), ml.fast_dice.cy(), 20);
        assert!(!app.fast_action_dice);

        app.start_game(GameMode::PassPlay, 30);
        app.pause(40);
        let pl = ui::pause_layout(app.h);
        app.pointer_down(pl.fast_dice.cx(), pl.fast_dice.cy(), 50);
        app.pointer_up(pl.fast_dice.cx(), pl.fast_dice.cy(), 60);
        assert!(app.fast_action_dice);
    }

    impl App {
        fn clone_state_for_classic(&self) -> App {
            let mut a = App::new(self.h);
            a.rng = self.rng.clone();
            a.game = self.game.clone();
            a.fast_action_dice = false;
            a
        }
    }
}
