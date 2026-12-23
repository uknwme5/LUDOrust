//! Pure Ludo rules engine.
//!
//! The board is a 15x15 grid. Every player owns four tokens. A token's state is
//! stored as an `i8` "progress":
//!
//! * `-1`      : in the yard
//! * `0..=50`  : on the 51 shared-track squares (relative to the player's start)
//! * `51..=55` : on the five coloured home-column squares
//! * `56`      : home (finished)
//!
//! A token needs a 6 to leave the yard and an exact roll to reach square 56.

pub const PLAYERS: usize = 4;
pub const TOKENS_PER_PLAYER: usize = 4;

pub const YARD: i8 = -1;
pub const FINISH: i8 = 56;
pub const LAST_TRACK: i8 = 50;
pub const HOME_COL_FIRST: i8 = 51;
pub const HOME_COL_LAST: i8 = 55;

/// Index into [`TRACK`] where each player enters the shared track.
/// Order: Red, Green, Yellow, Blue (clockwise).
pub const START_CELLS: [u8; 4] = [0, 13, 26, 39];

/// The 52 shared track squares as (column, row) grid coordinates.
pub const TRACK: [(u8, u8); 52] = [
    (1, 6),
    (2, 6),
    (3, 6),
    (4, 6),
    (5, 6),
    (6, 5),
    (6, 4),
    (6, 3),
    (6, 2),
    (6, 1),
    (6, 0),
    (7, 0),
    (8, 0),
    (8, 1),
    (8, 2),
    (8, 3),
    (8, 4),
    (8, 5),
    (9, 6),
    (10, 6),
    (11, 6),
    (12, 6),
    (13, 6),
    (14, 6),
    (14, 7),
    (14, 8),
    (13, 8),
    (12, 8),
    (11, 8),
    (10, 8),
    (9, 8),
    (8, 9),
    (8, 10),
    (8, 11),
    (8, 12),
    (8, 13),
    (8, 14),
    (7, 14),
    (6, 14),
    (6, 13),
    (6, 12),
    (6, 11),
    (6, 10),
    (6, 9),
    (5, 8),
    (4, 8),
    (3, 8),
    (2, 8),
    (1, 8),
    (0, 8),
    (0, 7),
    (0, 6),
];

/// Safe squares: the four start squares and the four star squares.
pub const SAFE_CELLS: [u8; 8] = [0, 8, 13, 21, 26, 34, 39, 47];

/// Five coloured squares leading from the track into the centre for each player.
pub const HOME_COLUMNS: [[(u8, u8); 5]; 4] = [
    [(1, 7), (2, 7), (3, 7), (4, 7), (5, 7)],
    [(7, 1), (7, 2), (7, 3), (7, 4), (7, 5)],
    [(13, 7), (12, 7), (11, 7), (10, 7), (9, 7)],
    [(7, 13), (7, 12), (7, 11), (7, 10), (7, 9)],
];

/// Top-left corner of each 6x6 yard in grid coordinates.
pub const YARD_ORIGINS: [(f32, f32); 4] = [(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)];

/// Centres of the four token slots inside a yard, relative to its origin.
pub const YARD_SLOTS: [(f32, f32); 4] = [(1.72, 1.72), (4.28, 1.72), (1.72, 4.28), (4.28, 4.28)];

/// A legal move for one token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub token: usize,
    pub from: i8,
    pub to: i8,
    pub enters: bool,
}

/// A token sent back to its yard by a capture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capture {
    pub player: usize,
    pub token: usize,
    pub progress: i8,
    pub cell: u8,
}

/// Outcome of a dice roll.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RollResult {
    pub value: u8,
    pub moves: Vec<Move>,
    pub triple_six: bool,
    pub six_streak: u8,
}

/// Everything that happened when a move was applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveResult {
    pub token: usize,
    pub from: i8,
    pub to: i8,
    /// Progress values the token visits, starting after leaving its old square.
    /// For a yard entry this is `[YARD, 0]` so the token visibly travels to its start.
    pub path: Vec<i8>,
    pub captures: Vec<Capture>,
    pub reached_home: bool,
    pub extra_turn: bool,
    pub winner: Option<usize>,
}

/// Complete state of a Ludo match.
#[derive(Clone, Debug)]
pub struct Game {
    tokens: [[i8; TOKENS_PER_PLAYER]; PLAYERS],
    active: [bool; PLAYERS],
    team: [u8; PLAYERS],
    current: usize,
    dice: u8,
    legal_moves: Vec<Move>,
    six_streak: u8,
    winner: Option<usize>,
    triple_six: bool,
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

impl Game {
    pub fn new() -> Self {
        Self::with_setup([true, true, true, true], [0, 1, 2, 3])
    }

    /// Create a match with specific active seats and team assignments.
    ///
    /// Seats with the same `team` id cannot capture one another and win
    /// together once all active seats on that team have finished all 4 tokens.
    pub fn with_setup(active: [bool; PLAYERS], team: [u8; PLAYERS]) -> Self {
        let first = (0..PLAYERS).find(|&p| active[p]).unwrap_or(0);
        Self {
            tokens: [[YARD; TOKENS_PER_PLAYER]; PLAYERS],
            active,
            team,
            current: first,
            dice: 0,
            legal_moves: Vec::new(),
            six_streak: 0,
            winner: None,
            triple_six: false,
        }
    }

    pub fn is_active(&self, player: usize) -> bool {
        self.active[player]
    }

    pub fn active_seats(&self) -> [bool; PLAYERS] {
        self.active
    }

    pub fn team(&self, player: usize) -> u8 {
        self.team[player]
    }

    pub fn teams(&self) -> [u8; PLAYERS] {
        self.team
    }

    /// Returns true when at least two active seats share a team id (e.g. 2v2).
    pub fn is_team_mode(&self) -> bool {
        for a in 0..PLAYERS {
            if !self.active[a] {
                continue;
            }
            for b in (a + 1)..PLAYERS {
                if self.active[b] && self.team[a] == self.team[b] {
                    return true;
                }
            }
        }
        false
    }

    pub fn team_home_count(&self, team_id: u8) -> usize {
        (0..PLAYERS)
            .filter(|&p| self.active[p] && self.team[p] == team_id)
            .map(|p| self.home_count(p))
            .sum()
    }

    pub fn team_total_tokens(&self, team_id: u8) -> usize {
        (0..PLAYERS)
            .filter(|&p| self.active[p] && self.team[p] == team_id)
            .count()
            * TOKENS_PER_PLAYER
    }

    pub fn winning_team(&self) -> Option<u8> {
        self.winner.map(|w| self.team[w])
    }

    pub fn current(&self) -> usize {
        self.current
    }

    pub fn dice(&self) -> u8 {
        self.dice
    }

    pub fn tokens(&self) -> &[[i8; TOKENS_PER_PLAYER]; PLAYERS] {
        &self.tokens
    }

    pub fn token(&self, player: usize, token: usize) -> i8 {
        self.tokens[player][token]
    }

    pub fn legal_moves(&self) -> &[Move] {
        &self.legal_moves
    }

    pub fn six_streak(&self) -> u8 {
        self.six_streak
    }

    pub fn winner(&self) -> Option<usize> {
        self.winner
    }

    pub fn is_triple_six(&self) -> bool {
        self.triple_six
    }

    pub fn home_count(&self, player: usize) -> usize {
        self.tokens[player]
            .iter()
            .filter(|&&p| p == FINISH)
            .count()
    }

    pub fn active_tokens(&self, player: usize) -> usize {
        self.tokens[player].iter().filter(|&&p| p != YARD).count()
    }

    /// True when all 4 of `player`'s tokens are locked inside the yard (base).
    pub fn all_tokens_in_yard(&self, player: usize) -> bool {
        self.tokens[player].iter().all(|&p| p == YARD)
    }

    /// Distinct die values (`1..=6`) that allow `player` to legally capture at
    /// least one opponent token on a non-safe shared-track square.
    ///
    /// Ignores safe/star squares, inactive seats, teammates (in 2v2), and
    /// moves that turn into the home column (`to > LAST_TRACK`).
    pub fn capture_roll_values(&self, player: usize) -> Vec<u8> {
        let mut vals = Vec::new();
        if !self.active[player] {
            return vals;
        }
        let my_team = self.team[player];
        for t in 0..TOKENS_PER_PLAYER {
            let from = self.tokens[player][t];
            if !(0..=LAST_TRACK).contains(&from) {
                continue;
            }
            let Some(from_cell) = Self::track_index(player, from) else {
                continue;
            };
            for die in 1..=6u8 {
                let to = from + die as i8;
                if to > LAST_TRACK {
                    continue;
                }
                let target_cell = ((from_cell as i16 + die as i16) % 52) as u8;
                if Self::is_safe_cell(target_cell) {
                    continue;
                }
                let hits_opp = (0..PLAYERS).any(|opp| {
                    opp != player
                        && self.active[opp]
                        && self.team[opp] != my_team
                        && (0..TOKENS_PER_PLAYER).any(|ot| {
                            let op = self.tokens[opp][ot];
                            (0..=LAST_TRACK).contains(&op)
                                && Self::track_index(opp, op) == Some(target_cell)
                        })
                });
                if hits_opp && !vals.contains(&die) {
                    vals.push(die);
                }
            }
        }
        vals
    }

    pub fn is_safe_cell(track_index: u8) -> bool {
        SAFE_CELLS.contains(&track_index)
    }

    /// Global track index for a player's token, if it is on the shared track.
    pub fn track_index(player: usize, progress: i8) -> Option<u8> {
        if (0..=LAST_TRACK).contains(&progress) {
            Some(((START_CELLS[player] as i16 + progress as i16) % 52) as u8)
        } else {
            None
        }
    }

    /// Is this player's token on a square where it cannot be captured?
    pub fn is_token_safe(&self, player: usize, token: usize) -> bool {
        let progress = self.tokens[player][token];
        if progress == YARD {
            return true;
        }
        if progress >= HOME_COL_FIRST {
            return true;
        }
        Self::track_index(player, progress)
            .map(Self::is_safe_cell)
            .unwrap_or(true)
    }

    fn compute_moves(tokens: &[[i8; TOKENS_PER_PLAYER]; PLAYERS], player: usize, die: u8) -> Vec<Move> {
        let mut moves = Vec::new();
        for token in 0..TOKENS_PER_PLAYER {
            let from = tokens[player][token];
            if from == YARD {
                if die == 6 {
                    moves.push(Move {
                        token,
                        from,
                        to: 0,
                        enters: true,
                    });
                }
            } else if from < FINISH {
                let to = from + die as i8;
                if to <= FINISH {
                    moves.push(Move {
                        token,
                        from,
                        to,
                        enters: false,
                    });
                }
            }
        }
        moves
    }

    /// Apply a dice roll (1..=6) for the current player.
    ///
    /// Three consecutive sixes forfeit the turn and produce no legal moves.
    pub fn roll(&mut self, value: u8) -> RollResult {
        assert!((1..=6).contains(&value), "dice value out of range: {value}");
        debug_assert!(self.winner.is_none(), "cannot roll after the game is won");

        self.dice = value;
        if value == 6 {
            self.six_streak = self.six_streak.saturating_add(1);
        } else {
            self.six_streak = 0;
        }

        self.triple_six = self.six_streak >= 3;
        self.legal_moves = if self.triple_six {
            Vec::new()
        } else {
            Self::compute_moves(&self.tokens, self.current, value)
        };

        RollResult {
            value,
            moves: self.legal_moves.clone(),
            triple_six: self.triple_six,
            six_streak: self.six_streak,
        }
    }

    /// Apply one of [`Game::legal_moves`] and report everything it caused.
    ///
    /// The turn still belongs to the same player afterwards. Call
    /// [`Game::end_turn`] when there is no extra turn.
    pub fn apply_move(&mut self, move_index: usize) -> MoveResult {
        let mv = self
            .legal_moves
            .get(move_index)
            .unwrap_or_else(|| panic!("invalid move index: {move_index}"))
            .clone();
        let player = self.current;

        let path: Vec<i8> = if mv.from == YARD {
            vec![YARD, 0]
        } else {
            ((mv.from + 1)..=mv.to).collect()
        };

        self.tokens[player][mv.token] = mv.to;

        let mut captures = Vec::new();
        if (0..=LAST_TRACK).contains(&mv.to) {
            let cell = Self::track_index(player, mv.to).expect("track index for track token");
            if !Self::is_safe_cell(cell) {
                for opponent in 0..PLAYERS {
                    if opponent == player
                        || !self.active[opponent]
                        || self.team[opponent] == self.team[player]
                    {
                        continue;
                    }
                    for token in 0..TOKENS_PER_PLAYER {
                        let progress = self.tokens[opponent][token];
                        if (0..=LAST_TRACK).contains(&progress)
                            && Self::track_index(opponent, progress) == Some(cell)
                        {
                            self.tokens[opponent][token] = YARD;
                            captures.push(Capture {
                                player: opponent,
                                token,
                                progress,
                                cell,
                            });
                        }
                    }
                }
            }
        }

        let reached_home = mv.to == FINISH;
        let my_team = self.team[player];
        let team_won = (0..PLAYERS)
            .filter(|&p| self.active[p] && self.team[p] == my_team)
            .all(|p| self.tokens[p].iter().all(|&pos| pos == FINISH));
        let winner = if team_won {
            self.winner = Some(player);
            Some(player)
        } else {
            None
        };

        // A six always earns another roll. Capturing or finishing a token does
        // too, even when the roll was not a six.
        let extra_turn = self.dice == 6 || !captures.is_empty() || reached_home;

        self.legal_moves.clear();
        self.triple_six = false;

        MoveResult {
            token: mv.token,
            from: mv.from,
            to: mv.to,
            path,
            captures,
            reached_home,
            extra_turn,
            winner,
        }
    }

    /// Hand the dice to the next active unfinished player, resetting per-turn state.
    pub fn end_turn(&mut self) {
        if self.winner.is_some() {
            return;
        }
        for offset in 1..=PLAYERS {
            let next = (self.current + offset) % PLAYERS;
            if self.active[next] && self.home_count(next) < TOKENS_PER_PLAYER {
                self.current = next;
                break;
            }
        }
        self.dice = 0;
        self.six_streak = 0;
        self.legal_moves.clear();
        self.triple_six = false;
    }

    /// Visual centre of a token, in continuous grid coordinates (0..15).
    pub fn token_grid_pos(player: usize, token: usize, progress: i8) -> (f32, f32) {
        if progress == YARD {
            let (ox, oy) = YARD_ORIGINS[player];
            let (sx, sy) = YARD_SLOTS[token % TOKENS_PER_PLAYER];
            return (ox + sx, oy + sy);
        }
        if (0..=LAST_TRACK).contains(&progress) {
            let cell = Self::track_index(player, progress).expect("valid track progress");
            let (c, r) = TRACK[cell as usize];
            return (c as f32 + 0.5, r as f32 + 0.5);
        }
        if (HOME_COL_FIRST..=HOME_COL_LAST).contains(&progress) {
            let (c, r) = HOME_COLUMNS[player][(progress - HOME_COL_FIRST) as usize];
            return (c as f32 + 0.5, r as f32 + 0.5);
        }
        Self::finish_grid_pos(player, token)
    }

    #[cfg(test)]
    pub(crate) fn debug_set_token(&mut self, player: usize, token: usize, progress: i8) {
        self.tokens[player][token] = progress;
    }

    #[cfg(test)]
    pub(crate) fn debug_set_current(&mut self, player: usize) {
        self.current = player % PLAYERS;
    }

    /// Centre of one of the four finish spots in the player's centre triangle.
    pub fn finish_grid_pos(player: usize, token: usize) -> (f32, f32) {
        // Local coordinates point outward from the centre for Yellow (right).
        let outward = [(1.08_f32, -0.27_f32), (1.08, 0.27), (0.72, -0.27), (0.72, 0.27)];
        let (d, l) = outward[token % TOKENS_PER_PLAYER];
        let (dx, dy) = match player {
            0 => (-1.0, 0.0), // Red goes left
            1 => (0.0, -1.0), // Green goes up
            2 => (1.0, 0.0),  // Yellow goes right
            _ => (0.0, 1.0),  // Blue goes down
        };
        // Rotate the local (d, l) pair into screen space.
        let (px, py) = (d * dx - l * dy, d * dy + l * dx);
        (7.5 + px, 7.5 + py)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_token(g: &mut Game, p: usize, t: usize, progress: i8) {
        g.tokens[p][t] = progress;
    }

    #[test]
    fn board_geometry_is_clockwise_and_complete() {
        // Consecutive track cells touch. At the four inner corners the path
        // turns diagonally around the centre home (indices 4->5, 17->18,
        // 30->31 and 43->44); everywhere else the cells share an edge.
        for i in 0..52 {
            let (c1, r1) = TRACK[i];
            let (c2, r2) = TRACK[(i + 1) % 52];
            let dc = (c1 as i32 - c2 as i32).abs();
            let dr = (r1 as i32 - r2 as i32).abs();
            let inner_corner = i == 4 || i == 17 || i == 30 || i == 43;
            let expected = if inner_corner { 2 } else { 1 };
            assert_eq!(dc + dr, expected, "track cells {i} and {} are not adjacent", (i + 1) % 52);
            assert!(dc <= 1 && dr <= 1);
        }
        // No duplicates on the shared track.
        let mut seen = std::collections::HashSet::new();
        for cell in TRACK {
            assert!(seen.insert(cell), "duplicate track cell {cell:?}");
        }
        assert_eq!(seen.len(), 52);
        // Start squares and home columns don't overlap.
        for p in 0..PLAYERS {
            let start = TRACK[START_CELLS[p] as usize];
            for (c, r) in HOME_COLUMNS[p] {
                assert_ne!(start, (c, r));
            }
        }
    }

    #[test]
    fn needs_six_to_leave_the_yard() {
        let mut g = Game::new();
        let r = g.roll(3);
        assert!(r.moves.is_empty());
        g.end_turn();
        assert_eq!(g.current(), 1);

        // Back around to Red.
        for _ in 0..3 {
            g.end_turn();
        }
        assert_eq!(g.current(), 0);
        let r = g.roll(6);
        assert_eq!(r.moves.len(), 4);
        assert!(r.moves.iter().all(|m| m.enters && m.to == 0));
    }

    #[test]
    fn entering_from_yard_and_extra_turn_on_six() {
        let mut g = Game::new();
        g.roll(6);
        let res = g.apply_move(2);
        assert_eq!(g.token(0, 2), 0);
        assert_eq!(res.path, vec![YARD, 0]);
        assert!(res.extra_turn);
        // Still Red's turn with the six streak intact.
        assert_eq!(g.current(), 0);
        assert_eq!(g.six_streak(), 1);
    }

    #[test]
    fn exact_roll_required_to_finish() {
        let mut g = Game::new();
        set_token(&mut g, 0, 0, 52); // three squares before home
        g.roll(5);
        assert!(g.legal_moves().is_empty(), "5 overshoots from 52");
        g.end_turn();
        for _ in 0..3 {
            g.end_turn();
        }
        g.roll(4);
        assert_eq!(g.legal_moves().len(), 1);
        let res = g.apply_move(0);
        assert!(res.reached_home);
        assert_eq!(g.token(0, 0), FINISH);
        assert!(res.extra_turn);
        assert_eq!(res.path, vec![53, 54, 55, 56]);
    }

    #[test]
    fn capture_sends_opponents_home_and_grants_extra_turn() {
        let mut g = Game::new();
        // Put Red just before Blue's token on a non-safe shared square.
        // Track index 19 = (10,6). Red start=0 -> progress 19. Blue start=39 -> progress (19-39+52)=32.
        set_token(&mut g, 0, 0, 15);
        set_token(&mut g, 3, 0, 32);
        set_token(&mut g, 3, 1, 32);
        g.roll(4); // 15 -> 19, captures two Blue tokens
        assert_eq!(g.legal_moves().len(), 1);
        let res = g.apply_move(0);
        assert_eq!(res.captures.len(), 2);
        assert!(res.captures.iter().all(|c| c.player == 3 && c.cell == 19));
        assert_eq!(g.token(3, 0), YARD);
        assert_eq!(g.token(3, 1), YARD);
        assert_eq!(g.token(0, 0), 19);
        assert!(res.extra_turn);
    }

    #[test]
    fn safe_squares_do_not_capture() {
        let mut g = Game::new();
        // Track index 8 is a star (safe). Red progress 4 + 4 = 8.
        set_token(&mut g, 0, 0, 4);
        // Green start=13 -> progress (8-13+52)=47.
        set_token(&mut g, 1, 0, 47);
        g.roll(4);
        let res = g.apply_move(0);
        assert!(res.captures.is_empty());
        assert_eq!(g.token(1, 0), 47);
        assert!(Game::is_safe_cell(8));
    }

    #[test]
    fn no_capture_in_home_column() {
        let mut g = Game::new();
        set_token(&mut g, 0, 0, 53);
        set_token(&mut g, 1, 0, 53);
        g.roll(1);
        let res = g.apply_move(0);
        assert!(res.captures.is_empty());
        assert_eq!(g.token(1, 0), 53);
    }

    #[test]
    fn three_sixes_forfeit_the_turn() {
        let mut g = Game::new();
        g.roll(6);
        g.apply_move(0);
        let r = g.roll(6);
        assert!(!r.triple_six);
        g.apply_move(0);
        let r = g.roll(6);
        assert!(r.triple_six);
        assert!(r.moves.is_empty());
        assert!(g.is_triple_six());
        g.end_turn();
        assert_eq!(g.current(), 1);
        assert_eq!(g.six_streak(), 0);
        assert!(!g.is_triple_six());
    }

    #[test]
    fn non_six_resets_the_six_streak() {
        let mut g = Game::new();
        g.roll(6);
        g.apply_move(0);
        let r = g.roll(2);
        assert_eq!(r.six_streak, 0);
    }

    #[test]
    fn full_win_flow() {
        let mut g = Game::new();
        for t in 0..3 {
            set_token(&mut g, 0, t, FINISH);
        }
        set_token(&mut g, 0, 3, 54);
        g.roll(2);
        let res = g.apply_move(0);
        assert_eq!(res.winner, Some(0));
        assert_eq!(g.winner(), Some(0));
        assert_eq!(g.home_count(0), 4);
        // Ending a turn after a win must not rotate the winner away.
        g.end_turn();
        assert_eq!(g.current(), 0);
    }

    #[test]
    fn grid_positions_are_inside_the_board() {
        for p in 0..PLAYERS {
            for t in 0..TOKENS_PER_PLAYER {
                for progress in [YARD, 0, 8, 26, 50, 51, 55, FINISH] {
                    let (x, y) = Game::token_grid_pos(p, t, progress);
                    assert!((0.0..15.0).contains(&x), "x={x} out of range");
                    assert!((0.0..15.0).contains(&y), "y={y} out of range");
                }
            }
        }
    }

    #[test]
    fn start_cells_belong_to_expected_players() {
        let start_positions = [(1.5, 6.5), (8.5, 1.5), (13.5, 8.5), (6.5, 13.5)];
        for p in 0..PLAYERS {
            assert_eq!(Game::token_grid_pos(p, 0, 0), start_positions[p]);
        }
    }

    #[test]
    fn one_vs_one_alternates_opposite_corners() {
        let mut g = Game::with_setup([true, false, true, false], [0, 1, 2, 3]);
        assert_eq!(g.current(), 0);
        g.end_turn();
        assert_eq!(g.current(), 2);
        g.end_turn();
        assert_eq!(g.current(), 0);
        assert!(!g.is_team_mode());
    }

    #[test]
    fn three_player_skips_blue() {
        let mut g = Game::with_setup([true, true, true, false], [0, 1, 2, 3]);
        assert_eq!(g.current(), 0);
        g.end_turn();
        assert_eq!(g.current(), 1);
        g.end_turn();
        assert_eq!(g.current(), 2);
        g.end_turn();
        assert_eq!(g.current(), 0);
    }

    #[test]
    fn two_vs_two_no_friendly_fire_and_requires_all_eight_home() {
        let mut g = Game::with_setup([true, true, true, true], [0, 1, 0, 1]);
        assert!(g.is_team_mode());
        // Track index 19 is non-safe. Red (0) progress 19, Yellow (2, teammate) progress (19-26+52)=45.
        set_token(&mut g, 0, 0, 15);
        set_token(&mut g, 2, 0, 45);
        g.roll(4);
        let res = g.apply_move(0);
        assert!(res.captures.is_empty(), "teammate must not be captured");
        assert_eq!(g.token(2, 0), 45);

        // Finishing all 4 Red tokens does NOT win yet because Yellow still has tokens left.
        for t in 0..4 {
            set_token(&mut g, 0, t, FINISH);
        }
        g.winner = None;
        // Turn rotation skips finished Red (0) and goes Green(1) -> Yellow(2) -> Blue(3) -> Green(1).
        g.debug_set_current(3);
        g.end_turn();
        assert_eq!(g.current(), 1);
        g.end_turn();
        assert_eq!(g.current(), 2);

        // Now finish Yellow's last token -> Team 0 wins with 8/8!
        for t in 0..3 {
            set_token(&mut g, 2, t, FINISH);
        }
        set_token(&mut g, 2, 3, 55);
        g.roll(1);
        let res = g.apply_move(0);
        assert_eq!(res.winner, Some(2));
        assert_eq!(g.winning_team(), Some(0));
        assert_eq!(g.team_home_count(0), 8);
        assert_eq!(g.team_total_tokens(0), 8);
    }

    #[test]
    fn capture_roll_values_respects_safe_squares_teams_and_home_turn() {
        let mut g = Game::with_setup([true, true, true, true], [0, 1, 0, 1]);
        assert!(g.all_tokens_in_yard(0));

        // Red at progress 15 (track 15).
        set_token(&mut g, 0, 0, 15);
        assert!(!g.all_tokens_in_yard(0));
        // Yellow (teammate) at track 17 -> progress 43 (must NOT be listed).
        set_token(&mut g, 2, 0, 43);
        // Blue (opponent) at track 19 -> progress 32 (non-safe, die = 4).
        set_token(&mut g, 3, 0, 32);
        // Green (opponent) at track 21 -> progress 8 (star/safe, must NOT be listed).
        set_token(&mut g, 1, 0, 8);
        assert_eq!(g.capture_roll_values(0), vec![4]);

        // Red at progress 49 (track 49):
        // - Blue at track 50 (progress 11): die 1 -> progress 50 (LAST_TRACK, valid capture!)
        // - Blue at track 51 (progress 12): die 2 -> progress 51 (home column, NOT a capture!)
        set_token(&mut g, 0, 1, 49);
        set_token(&mut g, 3, 1, 11);
        set_token(&mut g, 3, 2, 12);
        let mut caps = g.capture_roll_values(0);
        caps.sort();
        assert_eq!(caps, vec![1, 4]);
    }
}
