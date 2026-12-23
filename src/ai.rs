//! Computer opponents. The AI scores every legal move by cloning the game,
//! applying the move, and evaluating the resulting position from its own seat.

use crate::game::{Game, FINISH, HOME_COL_FIRST, LAST_TRACK, PLAYERS, TOKENS_PER_PLAYER, YARD};
use crate::rng::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub const ALL: [Difficulty; 3] = [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard];

    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "EASY",
            Difficulty::Normal => "NORMAL",
            Difficulty::Hard => "HARD",
        }
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL[index % Self::ALL.len()]
    }
}

impl Default for Difficulty {
    fn default() -> Self {
        Difficulty::Normal
    }
}

/// Pick one of the current player's legal moves. Returns `None` when no move
/// is possible.
pub fn choose_move(game: &Game, difficulty: Difficulty, rng: &mut Rng) -> Option<usize> {
    let moves = game.legal_moves();
    if moves.is_empty() {
        return None;
    }
    if moves.len() == 1 {
        return Some(0);
    }

    if difficulty == Difficulty::Easy && rng.next_f32() < 0.60 {
        return Some(rng.range(moves.len()));
    }

    let me = game.current();
    let noise = match difficulty {
        Difficulty::Easy => 22.0,
        Difficulty::Normal => 7.0,
        Difficulty::Hard => 0.0,
    };

    let mut best_index = 0usize;
    let mut best_score = f32::NEG_INFINITY;
    for (index, _) in moves.iter().enumerate() {
        let mut next = game.clone();
        next.apply_move(index);
        let mut score = evaluate(&next, me);
        if noise > 0.0 {
            score += (rng.next_f32() * 2.0 - 1.0) * noise;
        }
        if score > best_score {
            best_score = score;
            best_index = index;
        }
    }
    Some(best_index)
}

/// Static evaluation of a position from `me`'s point of view.
pub fn evaluate(game: &Game, me: usize) -> f32 {
    let my_team = game.team(me);
    let mut total = 0.0_f32;
    for player in 0..PLAYERS {
        if !game.is_active(player) {
            continue;
        }
        let sign = if game.team(player) == my_team { 1.0 } else { -1.0 };
        total += sign * evaluate_player(game, player);
    }
    total
}

fn evaluate_player(game: &Game, player: usize) -> f32 {
    let my_team = game.team(player);
    let mut score = 0.0_f32;

    for token in 0..TOKENS_PER_PLAYER {
        let progress = game.token(player, token);
        if progress == YARD {
            // A token waiting in the yard is worth less than one on the board,
            // which naturally encourages entering the board on a six.
            score -= 12.0;
            continue;
        }
        if progress == FINISH {
            score += 165.0;
            continue;
        }
        if progress >= HOME_COL_FIRST {
            // Safe and close to home.
            score += 74.0 + (progress - HOME_COL_FIRST) as f32 * 14.0;
            continue;
        }

        let Some(cell) = Game::track_index(player, progress) else {
            continue;
        };
        let mut value = 8.0 + progress as f32;
        let safe = Game::is_safe_cell(cell);
        if safe {
            value += 11.0;
        }

        for opp in 0..PLAYERS {
            if opp == player || !game.is_active(opp) || game.team(opp) == my_team {
                continue;
            }
            for opp_token in 0..TOKENS_PER_PLAYER {
                let opp_progress = game.token(opp, opp_token);
                if !(0..=LAST_TRACK).contains(&opp_progress) {
                    continue;
                }
                let Some(opp_cell) = Game::track_index(opp, opp_progress) else {
                    continue;
                };

                if !safe {
                    // How far behind us is this opponent? If 1..=6, they can
                    // capture us on their next roll.
                    let distance = (cell as i16 - opp_cell as i16 + 52) % 52;
                    if (1..=6).contains(&distance) {
                        value -= 34.0 - distance as f32 * 3.2;
                    }
                }

                // Small bonus when one of our tokens is in range to capture an
                // unprotected opponent token on our next roll.
                if !Game::is_safe_cell(opp_cell) {
                    let distance = (opp_cell as i16 - cell as i16 + 52) % 52;
                    if (1..=6).contains(&distance) {
                        value += 3.5 + (52 - opp_progress as i16) as f32 * 0.04;
                    }
                }
            }
        }

        score += value;
    }

    score
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::FINISH;

    #[test]
    fn hard_prefers_finishing_a_token() {
        let mut g = Game::new();
        g.debug_set_token(0, 0, FINISH);
        g.debug_set_token(0, 1, FINISH);
        g.debug_set_token(0, 2, 10);
        g.debug_set_token(0, 3, 54);
        g.roll(2);
        // Moves: token 2: 10 -> 12, token 3: 54 -> 56 (home).
        let idx = choose_move(&g, Difficulty::Hard, &mut Rng::from_seed(1)).unwrap();
        assert_eq!(g.legal_moves()[idx].token, 3);
        assert_eq!(g.legal_moves()[idx].to, FINISH);
    }

    #[test]
    fn hard_prefers_capturing_an_opponent() {
        let mut g = Game::new();
        // Red token 0 at progress 15 (track 15) -> 15 + 5 = 20.
        // Red token 1 at progress 14 -> 14 + 5 = 19, where Blue sits (progress 32
        // from start 39 => track 19).
        g.debug_set_token(0, 0, 15);
        g.debug_set_token(0, 1, 14);
        g.debug_set_token(3, 0, 32);
        g.roll(5);
        let idx = choose_move(&g, Difficulty::Hard, &mut Rng::from_seed(2)).unwrap();
        let chosen = &g.legal_moves()[idx];
        assert_eq!(chosen.token, 1);
        assert_eq!(chosen.to, 19);
    }

    #[test]
    fn hard_prefers_entering_when_stuck_in_yard() {
        let mut g = Game::new();
        g.debug_set_token(0, 0, 0);
        g.roll(6);
        let idx = choose_move(&g, Difficulty::Hard, &mut Rng::from_seed(3)).unwrap();
        // Any move is fine; just make sure a valid move is returned.
        assert!(idx < g.legal_moves().len());
    }

    #[test]
    fn returns_none_without_legal_moves() {
        let mut g = Game::new();
        g.roll(2);
        assert_eq!(choose_move(&g, Difficulty::Normal, &mut Rng::from_seed(4)), None);
    }

    #[test]
    fn chooses_for_each_seat_without_panicking() {
        let mut rng = Rng::from_seed(99);
        let mut g = Game::new();
        for _ in 0..400 {
            let value = rng.roll_die();
            g.roll(value);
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
    }
}
