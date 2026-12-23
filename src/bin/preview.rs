//! Development helper: renders UI states to PPM images on any machine with a
//! Rust toolchain. Used to generate the screenshots in `docs/screenshots/`.
//!
//! Usage: cargo run --release --bin preview -- <output-dir>

use std::env;
use std::fs::File;
use std::io::{BufWriter, Write};

use ludo::ai::{choose_move, Difficulty};
use ludo::app::{App, CpuMode, GameMode, PassMode, Phase, Screen, SettleReason};
use ludo::game::Game;
use ludo::render::Canvas;
use ludo::rng::Rng;
use ludo::ui::UiRenderer;

fn save_ppm(app: &App, dir: &str, name: &str) {
    let h = app.h.round() as usize;
    let mut renderer = UiRenderer::new(720, h);
    let mut canvas = Canvas::new(720, h);
    renderer.render(app, &mut canvas);
    let path = format!("{dir}/{name}.ppm");
    let file = File::create(&path).expect("create ppm");
    let mut w = BufWriter::new(file);
    write!(w, "P6\n{} {}\n255\n", canvas.w, canvas.h).unwrap();
    let mut rgb = Vec::with_capacity(canvas.w * canvas.h * 3);
    for px in canvas.pixels.chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    w.write_all(&rgb).unwrap();
    println!("{name}: {path}");
}

/// A friendly-looking mid-game position reached through the real rules engine.
fn scripted_game(app: &mut App) {
    app.start_game(GameMode::Cpu, 0);
    let g: &mut Game = &mut app.game;

    fn turn(g: &mut Game, rolls: &[u8], picks: &[usize]) {
        for (&roll, &pick) in rolls.iter().zip(picks) {
            g.roll(roll);
            if pick < g.legal_moves().len() {
                g.apply_move(pick);
            }
        }
        g.end_turn();
    }

    // Red opens, then everyone gets a few tokens moving.
    turn(g, &[6, 5], &[0, 0]); // Red: token 0 enters, moves to 5
    turn(g, &[6, 6, 3], &[0, 0, 0]); // Green: enters, 0->6, 6->9
    turn(g, &[6, 2], &[0, 0]); // Yellow: enters, 0->2
    turn(g, &[6, 4], &[0, 0]); // Blue: enters, 0->4
    turn(g, &[6, 2, 4], &[1, 1, 0]); // Red: second token enters, 0->2, first 5->9
    turn(g, &[6, 5], &[1, 1]); // Green: second token enters, 0->5
    turn(g, &[6, 5], &[1, 1]); // Yellow: second token enters, 0->5
    turn(g, &[6, 3], &[1, 1]); // Blue: second token enters, 0->3

    // Now it is Red's turn with an interesting spread on the board.
    app.phase = Phase::Roll { since: 1000 };
    app.toast = None;
    app.now = 5_000;
}

fn find_red_win_seed() -> u64 {
    for seed in 1..500u64 {
        let mut rng = Rng::from_seed(seed);
        let mut g = Game::new();
        let mut guard = 0;
        while g.winner().is_none() && guard < 20_000 {
            guard += 1;
            let v = rng.roll_die();
            g.roll(v);
            if let Some(idx) = choose_move(&g, Difficulty::Normal, &mut rng) {
                let res = g.apply_move(idx);
                if res.winner.is_some() {
                    break;
                }
                if !res.extra_turn {
                    g.end_turn();
                }
            } else {
                g.end_turn();
            }
        }
        if g.winner() == Some(0) {
            return seed;
        }
    }
    panic!("no red-winning seed found");
}

fn run_cpu_game_to_over(seed: u64, h: f32) -> App {
    let mut app = App::new(h);
    app.rng = Rng::from_seed(seed);
    app.fast_action_dice = false;
    app.start_game(GameMode::Cpu, 0);
    app.is_cpu = [true, true, true, true];
    let mut now = 0u64;
    for _ in 0..2_000_000 {
        app.update(now);
        if let Phase::GameOver { .. } = app.phase {
            // Let confetti fall into frame.
            app.now = now + 1400;
            break;
        }
        now += 40;
    }
    assert!(matches!(app.phase, Phase::GameOver { .. }), "game did not finish");
    app
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let dir = args.get(1).cloned().unwrap_or_else(|| "docs/screenshots".to_string());
    std::fs::create_dir_all(&dir).expect("create output dir");

    // 1. Menu at the 20:9 logical height (vs CPU + Pass & Play).
    let mut menu = App::new(1600.0);
    menu.now = 1_200;
    save_ppm(&menu, &dir, "menu");

    let mut menu_pass = App::new(1600.0);
    menu_pass.mode = GameMode::PassPlay;
    menu_pass.pass_mode = PassMode::TwoVTwo;
    menu_pass.muted = true;
    menu_pass.now = 1_200;
    save_ppm(&menu_pass, &dir, "menu_pass");

    let mut menu_short = App::new(1280.0);
    menu_short.now = 1_200;
    save_ppm(&menu_short, &dir, "menu_short");

    // 2. Mid-game, human turn to roll (4P FFA).
    let mut game = App::new(1600.0);
    scripted_game(&mut game);
    save_ppm(&game, &dir, "game_roll");

    // 2b. 2v2 Dual-Control board.
    let mut two_v_two = App::new(1600.0);
    two_v_two.cpu_mode = CpuMode::TwoVTwo;
    two_v_two.start_game(GameMode::Cpu, 0);
    two_v_two.phase = Phase::Rolling { since: 1_000, face: 6 };
    two_v_two.now = 1_190;
    save_ppm(&two_v_two, &dir, "game_2v2_roll");

    // 2c. 1v1 board showing dimmed inactive yards.
    let mut one_v_one = App::new(1600.0);
    one_v_one.cpu_mode = CpuMode::OneVOne;
    one_v_one.start_game(GameMode::Cpu, 0);
    one_v_one.phase = Phase::Roll { since: 1_000 };
    one_v_one.now = 1_200;
    save_ppm(&one_v_one, &dir, "game_1v1");

    // 3. Human rolled a six, and must now pick a token.
    game.game.roll(6);
    game.phase = Phase::Choose { since: 4_000 };
    game.now = 4_450;
    save_ppm(&game, &dir, "game_choose");

    // 4. Pause overlay.
    game.phase = Phase::Roll { since: 1_000 };
    game.paused = true;
    game.pause_started = 4_500;
    game.now = 4_600;
    save_ppm(&game, &dir, "pause");

    // 5. Compact-height game screen (16:9-ish).
    let mut compact = App::new(1280.0);
    scripted_game(&mut compact);
    compact.h = 1280.0;
    save_ppm(&compact, &dir, "game_roll_short");

    // 6. Victory overlay with confetti (find a seed that lets "YOU" win).
    let seed = find_red_win_seed();
    println!("red-winning seed: {seed}");
    let over = run_cpu_game_to_over(seed, 1600.0);
    assert_eq!(over.game.winner(), Some(0));
    assert_eq!(over.screen, Screen::Game);
    assert!(matches!(over.phase, Phase::GameOver { .. }));
    let _ = (SettleReason::RoundOver, choose_move);
    save_ppm(&over, &dir, "game_over");

    println!("done");
}
