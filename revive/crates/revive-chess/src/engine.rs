//! The Kindle's moves: it tries every move, every answer to it and so on (alpha-beta), one
//! step deeper each time until its time is up, and values what it finds by pieces and places.
//!
//! The weaker levels look less far ahead and see values with an error, so they make mistakes
//! of about that size. The idea is from Inkwell's chess (MIT, Pragyaan Gaur); the code is not.
use cozy_chess::{Board, Color, Move, Piece, Square};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    Beginner,
    #[default]
    Easy,
    Medium,
    Hard,
}

/// How a move is looked for.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Half-moves looked ahead, exchanges of pieces not counted.
    pub depth: i32,
    pub time: Duration,
    /// The error in the value of a move, in hundredths of a pawn.
    pub error: i32,
}

impl Level {
    pub const ALL: [Level; 4] = [Level::Beginner, Level::Easy, Level::Medium, Level::Hard];

    pub fn limits(self) -> Limits {
        let (depth, ms, error) = match self {
            Level::Beginner => (1, 1000, 220),
            Level::Easy => (2, 1000, 150),
            Level::Medium => (3, 2000, 70),
            // The small error makes it play different openings.
            Level::Hard => (40, 4000, 6),
        };
        Limits { depth, time: Duration::from_millis(ms), error }
    }
}

/// In hundredths of a pawn, in the order of `Piece`.
const VALUE: [i32; 6] = [100, 320, 330, 500, 900, 0];
const MATE: i32 = 30_000;
/// Above it a value means mate, `MATE - value` half-moves away.
const SURE: i32 = MATE - 1000;
const LONGEST: usize = 48;
/// Positions remembered: 16 bytes each.
const TABLE: usize = 1 << 16;

/// The best move for the side to move in the last of `history` (the game so far), or `None`
/// if there is no move or `stop` was set.
pub fn think(history: &[Board], limits: &Limits, seed: u64, stop: &AtomicBool) -> Option<Move> {
    let board = history.last()?;
    let mut rng = seed | 1;
    let mut error = || {
        // xorshift: any order will do
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng % (2 * limits.error as u64 + 1)) as i32 - limits.error
    };
    let mut moves: Vec<(i32, Move, i32)> = ordered(board, false, 0, &[None; 2]).into_iter().map(|(_, m)| (0, m, error())).collect();
    if moves.len() < 2 {
        return moves.first().map(|m| m.1);
    }
    let mut s = Search {
        path: history.iter().rev().take(board.halfmove_clock() as usize + 1).rev().map(Board::hash).collect(),
        table: vec![Seen::default(); TABLE],
        killers: [[None; 2]; LONGEST + 1],
        nodes: 0,
        end: Instant::now() + limits.time,
        stop,
        stopped: false,
    };
    for depth in 1..=limits.depth {
        let mut best = -MATE;
        let mut tried = 0;
        for m in &mut moves {
            // A move that is worse by more than two errors cannot be chosen: no need to know how bad.
            let value = -s.search(&after(board, m.1), depth - 1, 1, -MATE, MATE.min(-best + 2 * limits.error));
            if s.stopped {
                break;
            }
            m.0 = value;
            best = best.max(value);
            tried += 1;
        }
        // Cut short: the moves come best first, so those tried hold the best one known. The
        // others still have the value of the round before, which says nothing here.
        if tried > 0 {
            moves[tried..].iter_mut().for_each(|m| m.0 = -MATE);
        }
        moves.sort_by_key(|m| -m.0);
        if s.stopped || moves[0].0.abs() > SURE {
            break;
        }
    }
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let sure = moves[0].0 > SURE;
    // The first of equals: of a later one it is only known that it is no better.
    moves.iter().min_by_key(|m| if sure { -m.0 } else { -m.0 - m.2 }).map(|m| m.1)
}

fn after(b: &Board, m: Move) -> Board {
    let mut b = b.clone();
    b.play_unchecked(m);
    b
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Bound {
    #[default]
    Exact,
    AtLeast,
    AtMost,
}

#[derive(Clone, Copy, Default)]
struct Seen {
    hash: u64,
    value: i16,
    best: u16,
    depth: i8,
    bound: Bound,
}

struct Search<'a> {
    /// The positions that led here, which would be a repetition.
    path: Vec<u64>,
    table: Vec<Seen>,
    /// Quiet moves that were too good for the other side at the same depth.
    killers: [[Option<Move>; 2]; LONGEST + 1],
    nodes: u32,
    end: Instant,
    stop: &'a AtomicBool,
    stopped: bool,
}

impl Search<'_> {
    /// The value for the side to move, if it is between `low` and `high`.
    fn search(&mut self, b: &Board, depth: i32, ply: usize, mut low: i32, high: i32) -> i32 {
        if self.nodes & 511 == 0 {
            self.stopped |= self.stop.load(Ordering::Relaxed) || Instant::now() > self.end;
        }
        self.nodes = self.nodes.wrapping_add(1);
        if self.stopped {
            return 0;
        }
        let hash = b.hash();
        if b.halfmove_clock() >= 100 || self.path.contains(&hash) || bare(b) {
            return 0;
        }
        let check = !b.checkers().is_empty();
        let depth = depth + check as i32;
        if depth <= 0 || ply >= LONGEST {
            return self.exchanges(b, low, high);
        }
        let slot = hash as usize % TABLE;
        let seen = self.table[slot];
        let known = seen.hash == hash;
        if known && seen.depth as i32 >= depth {
            let v = from_table(seen.value as i32, ply);
            if seen.bound == Bound::Exact || seen.bound == Bound::AtLeast && v >= high || seen.bound == Bound::AtMost && v <= low {
                return v;
            }
        }
        self.path.push(hash);
        // So good that even passing would do: not looked at further. Not with pawns only,
        // where having to move can lose.
        if depth >= 3 && !check && high < SURE && pieces(b, b.side_to_move()) > 0 && value(b) >= high {
            if let Some(passed) = b.null_move() {
                let v = -self.search(&passed, depth - 3, ply + 1, -high, 1 - high);
                if v >= high && !self.stopped {
                    self.path.pop();
                    return high;
                }
            }
        }
        let start = low;
        let (mut best, mut best_move) = (-MATE, 0);
        let moves = ordered(b, false, if known { seen.best } else { 0 }, &self.killers[ply]);
        if moves.is_empty() {
            self.path.pop();
            return if check { ply as i32 - MATE } else { 0 };
        }
        for (n, (order, m)) in moves.into_iter().enumerate() {
            let next = after(b, m);
            // Late quiet moves are rarely good: a shorter look first.
            let late = n > 3 && depth >= 3 && order < KILLER && !check;
            let mut v = if late { -self.search(&next, depth - 2, ply + 1, -low - 1, -low) } else { low + 1 };
            if v > low {
                v = -self.search(&next, depth - 1, ply + 1, -high, -low);
            }
            if self.stopped {
                break;
            }
            if v > best {
                (best, best_move) = (v, code(m));
            }
            low = low.max(v);
            if low >= high {
                if order < KILLER {
                    self.killers[ply] = [Some(m), self.killers[ply][0]];
                }
                break;
            }
        }
        self.path.pop();
        if self.stopped {
            return 0;
        }
        let bound = if best >= high { Bound::AtLeast } else if best <= start { Bound::AtMost } else { Bound::Exact };
        self.table[slot] = Seen { hash, value: to_table(best, ply) as i16, best: best_move, depth: depth as i8, bound };
        best
    }

    /// Only pieces taking each other, until the position is quiet.
    fn exchanges(&mut self, b: &Board, mut low: i32, high: i32) -> i32 {
        self.nodes = self.nodes.wrapping_add(1);
        let mut best = value(b);
        if best >= high {
            return best;
        }
        low = low.max(best);
        for (_, m) in ordered(b, true, 0, &[None; 2]) {
            let v = -self.exchanges(&after(b, m), -high, -low);
            best = best.max(v);
            low = low.max(v);
            if low >= high {
                break;
            }
        }
        best
    }
}

/// Mates are kept as seen from the position, not from the start of the search.
fn to_table(v: i32, ply: usize) -> i32 {
    if v.abs() > SURE { v + v.signum() * ply as i32 } else { v }
}

fn from_table(v: i32, ply: usize) -> i32 {
    if v.abs() > SURE { v - v.signum() * ply as i32 } else { v }
}

/// A move in 16 bits; never 0, because no move stays on a1.
fn code(m: Move) -> u16 {
    m.from as u16 | (m.to as u16) << 6 | m.promotion.map_or(0, |p| p as u16) << 12
}

const KILLER: i32 = 5000;

/// The moves (`taking`: only those that take a piece), likely good ones first.
fn ordered(b: &Board, taking: bool, first: u16, killers: &[Option<Move>; 2]) -> Vec<(i32, Move)> {
    let them = b.colors(!b.side_to_move());
    let mut out = Vec::with_capacity(48);
    b.generate_moves(|mut of| {
        if taking {
            of.to &= them;
        }
        let own = VALUE[of.piece as usize];
        out.extend(of.into_iter().map(|m| {
            let order = if first != 0 && code(m) == first {
                1 << 20
            } else if let Some(p) = b.piece_on(m.to).filter(|_| them.has(m.to)) {
                10_000 + VALUE[p as usize] * 8 - own / 10
            } else if m.promotion == Some(Piece::Queen) {
                9000
            } else if killers.contains(&Some(m)) {
                KILLER
            } else {
                centre(m.to) - centre(m.from)
            };
            (order, m)
        }));
        false
    });
    out.sort_by_key(|m| -m.0);
    out
}

/// 0 at the edge to 6 on the four squares in the middle.
fn centre(s: Square) -> i32 {
    7 - (2 * s.file() as i32 - 7).abs().max((2 * s.rank() as i32 - 7).abs())
}

/// The value of the pieces of `c` without pawns.
fn pieces(b: &Board, c: Color) -> i32 {
    [Piece::Knight, Piece::Bishop, Piece::Rook, Piece::Queen].iter().map(|&p| b.colored_pieces(c, p).len() as i32 * VALUE[p as usize]).sum()
}

/// Nobody can win: only kings, or one knight or bishop more.
pub(crate) fn bare(b: &Board) -> bool {
    b.occupied().len() <= 3 && (b.pieces(Piece::Pawn) | b.pieces(Piece::Rook) | b.pieces(Piece::Queen)).is_empty()
}

/// How good the position is for the side to move: pieces, and where they stand.
fn value(b: &Board) -> i32 {
    let us = b.side_to_move();
    side(b, us) - side(b, !us)
}

fn side(b: &Board, c: Color) -> i32 {
    let rank = |s: Square| s.rank().relative_to(c) as i32;
    // For each column and its neighbours: how many own pawns, and how far (from our side) the
    // other's hindmost pawn is.
    let (mut own, mut behind) = ([0; 10], [0; 10]);
    let pawns = b.colored_pieces(c, Piece::Pawn);
    for s in pawns {
        own[s.file() as usize + 1] += 1;
    }
    for s in b.colored_pieces(!c, Piece::Pawn) {
        let far = &mut behind[s.file() as usize + 1];
        *far = rank(s).max(*far);
    }
    let mut v = 0;
    for s in pawns {
        let (f, r) = (s.file() as usize + 1, rank(s));
        v += VALUE[0] + centre(s) * 3 + r * 2;
        if own[f] > 1 {
            v -= 10;
        }
        if own[f - 1] + own[f + 1] == 0 {
            v -= 12;
        }
        // Nothing can stop it but pieces.
        if behind[f - 1].max(behind[f]).max(behind[f + 1]) <= r {
            v += r * r * 3;
        }
    }
    for s in b.colored_pieces(c, Piece::Knight) {
        v += VALUE[1] + centre(s) * 7 - 15;
    }
    let bishops = b.colored_pieces(c, Piece::Bishop);
    for s in bishops {
        v += VALUE[2] + centre(s) * 4 - if rank(s) == 0 { 15 } else { 0 };
    }
    if bishops.len() > 1 {
        v += 30;
    }
    for s in b.colored_pieces(c, Piece::Rook) {
        let f = s.file() as usize + 1;
        v += VALUE[3] + if own[f] > 0 { 0 } else if behind[f] > 0 { 12 } else { 22 } + if rank(s) == 6 { 15 } else { 0 };
    }
    for s in b.colored_pieces(c, Piece::Queen) {
        v += VALUE[4] + centre(s) * 2;
    }
    let (king, theirs) = (b.king(c), b.king(!c));
    let danger = pieces(b, !c);
    if danger >= 1400 {
        // In a corner behind its pawns.
        let f = king.file() as usize + 1;
        v -= rank(king) * 25 + if (4..=6).contains(&f) { 25 } else { 0 };
        v += (f - 1..=f + 1).filter(|&f| own[f] > 0).count() as i32 * 8;
    } else {
        v += centre(king) * 6;
        // Drives a lonely king to the edge, with the own king coming closer.
        if danger == 0 && b.colored_pieces(!c, Piece::Pawn).is_empty() {
            let (f, r) = (theirs.file() as i32, theirs.rank() as i32);
            let apart = (king.file() as i32 - f).abs() + (king.rank() as i32 - r).abs();
            v += ((2 * f - 7).abs() + (2 * r - 7).abs()) * 5 + (14 - apart) * 4;
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    static STOP: AtomicBool = AtomicBool::new(false);

    fn best(fen: &str, limits: Limits) -> String {
        think(&[fen.parse().unwrap()], &limits, 7, &STOP).unwrap().to_string()
    }

    fn exact(depth: i32) -> Limits {
        Limits { depth, time: Duration::from_secs(20), error: 0 }
    }

    #[test]
    fn finds_mates_and_takes_what_is_free() {
        // Rook to the last rank.
        assert_eq!(best("6k1/5ppp/8/8/8/8/5PPP/3R2K1 w - - 0 1", exact(3)), "d1d8");
        // Two rooks: mate in two, so four positions.
        assert_eq!(play_on("7k/8/8/8/8/8/R7/1R4K1 w - - 0 1", exact(4)), (4, Some(Color::Black)));
        // A queen left alone; and one that is guarded by a pawn.
        assert_eq!(best("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1", exact(2)), "d1d5");
        assert_ne!(best("4k3/8/4p3/3p4/8/8/8/3QK3 w - - 0 1", exact(2)), "d1d5");
    }

    #[test]
    fn has_no_move_when_the_game_is_over_or_it_is_told_to_stop() {
        let mate: Board = "3R2k1/5ppp/8/8/8/8/5PPP/6K1 b - - 0 1".parse().unwrap();
        assert_eq!(think(&[mate], &exact(3), 1, &STOP), None);
        assert_eq!(think(&[], &exact(3), 1, &STOP), None);
        assert_eq!(think(&[Board::default()], &exact(9), 1, &AtomicBool::new(true)), None);
    }

    #[test]
    fn keeps_to_its_time() {
        let t = Instant::now();
        let limits = Limits { depth: 40, time: Duration::from_millis(100), error: 0 };
        assert!(think(&[Board::default()], &limits, 1, &STOP).is_some());
        assert!(t.elapsed() < Duration::from_millis(400), "{:?}", t.elapsed());
    }

    /// Plays both sides to the end; how many half-moves it took and who was mated.
    fn play_on(fen: &str, limits: Limits) -> (usize, Option<Color>) {
        let mut history: Vec<Board> = vec![fen.parse().unwrap()];
        loop {
            let b = history.last().unwrap();
            let Some(m) = think(&history, &limits, history.len() as u64, &STOP) else {
                return (history.len(), (!b.checkers().is_empty()).then_some(b.side_to_move()));
            };
            if b.halfmove_clock() >= 100 || bare(b) {
                return (history.len(), None);
            }
            history.push(after(b, m));
        }
    }

    #[test]
    fn mates_a_lonely_king() {
        for fen in ["8/8/8/3k4/8/8/8/KQ6 w - - 0 1", "8/8/8/3k4/8/8/8/KR6 w - - 0 1", "8/8/4k3/8/8/8/4P3/K3R3 w - - 0 1"] {
            assert_eq!(play_on(fen, exact(7)).1, Some(Color::Black), "{fen}");
        }
    }

    #[test]
    fn the_winning_side_does_not_repeat_itself() {
        // The same three positions twice already: once more is a draw, and White is a queen up.
        let mut history: Vec<Board> = vec!["6k1/5ppp/8/8/8/8/5PPP/Q5K1 w - - 0 1".parse().unwrap()];
        for _ in 0..2 {
            for m in ["a1b1", "g8f8", "b1a1", "f8g8"] {
                history.push(after(history.last().unwrap(), m.parse().unwrap()));
            }
        }
        let m = think(&history, &exact(5), 1, &STOP).unwrap();
        assert!(!history.contains(&after(history.last().unwrap(), m)), "{m}");
    }

    #[test]
    fn a_position_has_the_same_value_from_both_sides() {
        let flip = |fen: &str| {
            let mut parts = fen.split(' ');
            let swap = |c: char| if c.is_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() };
            let rows: Vec<String> = parts.next().unwrap().split('/').rev().map(|r| r.chars().map(swap).collect()).collect();
            format!("{} {} - - 0 1", rows.join("/"), if parts.next() == Some("w") { "b" } else { "w" })
        };
        for fen in ["r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2PP1N2/PP3PPP/RNBQ1RK1 w - - 0 7", "8/5pk1/6p1/3R4/8/1r4P1/5PK1/8 b - - 0 1", "8/8/8/3k4/8/8/P7/KR6 w - - 0 1"] {
            let (a, b): (Board, Board) = (fen.parse().unwrap(), flip(fen).parse().unwrap());
            assert_eq!(value(&a), value(&b), "{fen}");
        }
    }
}
