//! Puzzles: find the moves that win. They come from the free (CC0) list of Lichess, picked by
//! `tools/pick-puzzles.py`: `EACH` for every level, from easy to hard.
use cozy_chess::util::parse_uci_move;
use cozy_chess::{Board, Color, Move};

use crate::{End, Game, Level};

const PUZZLES: &str = include_str!("../puzzles.txt");
/// Puzzles of one level.
pub const EACH: usize = 750;

pub struct Puzzle {
    pub level: Level,
    /// Which one of its level, from 0.
    pub number: usize,
    /// How hard it is, on the scale of Lichess.
    pub rating: u16,
    pub game: Game,
    /// The moves of both sides that solve it.
    answer: Vec<Move>,
}

fn line(level: Level, number: usize) -> &'static str {
    PUZZLES.lines().nth(level as usize * EACH + number % EACH).unwrap_or_default()
}

fn rating(line: &str) -> Option<u16> {
    line.split(' ').next()?.parse().ok()
}

/// The ratings of the easiest and the hardest puzzle of a level.
pub fn range(level: Level) -> (u16, u16) {
    let at = |n| rating(line(level, n)).unwrap_or(0);
    (at(0), at(EACH - 1))
}

impl Puzzle {
    /// The other side has just moved. `number` counts from 0.
    pub fn open(level: Level, number: usize) -> Option<Puzzle> {
        let line = line(level, number);
        let mut words = line.split(' ').skip(1);
        // The two counters every position is written with do not matter here.
        let board: Board = format!("{} 0 1", words.by_ref().take(4).collect::<Vec<_>>().join(" ")).parse().ok()?;
        let mut game = Game::from_board(board, !board_side(line)?);
        // Read along a second game: each move is written for the position it is played in.
        let mut ahead = game.clone();
        let mut answer = Vec::new();
        for word in words {
            let m = parse_uci_move(ahead.board(), word).ok()?;
            ahead.play(m).then(|| answer.push(m))?;
        }
        game.play(*answer.first()?);
        Some(Puzzle { level, number: number % EACH, rating: rating(line)?, game, answer })
    }

    pub fn done(&self) -> bool {
        self.game.names().len() >= self.answer.len() || matches!(self.game.end(), Some(End::Mate(_)))
    }

    /// The move to find now.
    pub fn wanted(&self) -> Option<Move> {
        self.answer.get(self.game.names().len()).copied().filter(|_| !self.done())
    }

    /// Plays `m` and the answer to it if it is right. Another way to mate is right as well.
    pub fn play(&mut self, m: Move) -> bool {
        let mut after = self.game.clone();
        if self.done() || !after.play(m) || Some(m) != self.wanted() && !matches!(after.end(), Some(End::Mate(_))) {
            return false;
        }
        self.game = after;
        if let Some(reply) = self.wanted() {
            self.game.play(reply);
        }
        true
    }

    /// Plays the rest of the answer.
    pub fn show(&mut self) {
        while let Some(m) = self.wanted() {
            self.game.play(m);
        }
    }
}

/// Who moves first, which is not the one who solves it.
fn board_side(line: &str) -> Option<Color> {
    match line.split(' ').nth(2)? {
        "w" => Some(Color::White),
        "b" => Some(Color::Black),
        _ => None,
    }
}

/// The level chosen last, and how many puzzles of each level are done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub level: Level,
    done: [usize; 4],
}

impl Progress {
    pub fn done(&self) -> usize {
        self.done[self.level as usize]
    }

    /// One more is done; after the last one of a level it starts again.
    pub fn count(&mut self) {
        let done = &mut self.done[self.level as usize];
        *done = (*done + 1) % EACH;
    }

    pub fn to_text(&self) -> String {
        let [a, b, c, d] = self.done;
        format!("{} {a} {b} {c} {d}\n", self.level as usize + 1)
    }

    /// Reads `to_text`; what is missing or makes no sense counts as nothing.
    pub fn from_text(text: &str) -> Progress {
        let mut numbers = text.split_whitespace().map(|w| w.parse::<usize>().unwrap_or(0));
        let level = Level::ALL.get(numbers.next().unwrap_or(0).wrapping_sub(1)).copied().unwrap_or_default();
        let mut done = [0; 4];
        done.iter_mut().zip(numbers).for_each(|(d, n)| *d = if n < EACH { n } else { 0 });
        Progress { level, done }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_puzzle_can_be_solved() {
        assert_eq!(PUZZLES.lines().count(), EACH * Level::ALL.len());
        for level in Level::ALL {
            let mut before = 0;
            for n in 0..EACH {
                let mut p = Puzzle::open(level, n).unwrap_or_else(|| panic!("{level:?} {n}: {}", line(level, n)));
                assert!(p.rating >= before, "from easy to hard");
                before = p.rating;
                // The last move is the owner's, so both sides have an even number together.
                assert!(p.answer.len() % 2 == 0 && !p.done());
                assert_eq!(Some(p.game.board().side_to_move()), p.game.you);
                while let Some(m) = p.wanted() {
                    assert!(p.play(m), "{level:?} {n}");
                }
                assert!(p.done() && p.game.names().len() == p.answer.len(), "{level:?} {n}");
            }
        }
        let ranges = Level::ALL.map(range);
        assert!(ranges.windows(2).all(|r| r[0].1 < r[1].0), "{ranges:?}");
    }

    fn puzzle(text: &str, moves: &str) -> Puzzle {
        let board: Board = text.parse().unwrap();
        let you = !board.side_to_move();
        let mut game = Game::from_board(board, you);
        let answer: Vec<Move> = moves.split(' ').map(|m| m.parse().unwrap()).collect();
        game.play(answer[0]);
        Puzzle { level: Level::Easy, number: 0, rating: 1000, game, answer }
    }

    #[test]
    fn a_wrong_move_changes_nothing_and_a_right_one_is_answered() {
        // Black walks to h8; the rooks mate in two.
        let mut p = puzzle("6k1/8/8/8/8/8/R7/1R4K1 b - - 0 1", "g8h8 b1b7 h8g8 a2a8");
        assert!(!p.play("a2a3".parse().unwrap()) && !p.play("a2h7".parse().unwrap()));
        assert_eq!((p.game.names().len(), p.done()), (1, false));
        assert!(p.play("b1b7".parse().unwrap()));
        assert_eq!((p.game.names().last(), p.done()), (Some("Kg8"), false));
        assert!(p.play("a2a8".parse().unwrap()));
        assert_eq!((p.game.end(), p.wanted(), p.done()), (Some(End::Mate(Color::White)), None, true));
        assert!(!p.play("a8a7".parse().unwrap()));
    }

    #[test]
    fn another_mate_counts_and_the_answer_can_be_shown() {
        // Two rooks can mate on the last rank; the answer names only one of them.
        let start = ("7k/1R6/8/8/8/8/8/R1R3K1 b - - 0 1", "h8g8 a1a8");
        let mut p = puzzle(start.0, start.1);
        assert!(!p.play("b7b1".parse().unwrap()));
        assert!(p.play("c1c8".parse().unwrap()) && p.done());
        let mut p = puzzle(start.0, start.1);
        p.show();
        assert_eq!((p.done(), p.game.names().last()), (true, Some("Ra8#")));
    }

    #[test]
    fn progress_comes_back_and_damaged_text_is_no_harm() {
        let mut p = Progress { level: Level::Hard, done: [3, 0, 12, EACH - 1] };
        assert_eq!(Progress::from_text(&p.to_text()), p);
        p.count();
        assert_eq!(p.done(), 0, "from the start again");
        p.level = Level::Medium;
        p.count();
        assert_eq!((p.done(), Progress::from_text(&p.to_text())), (13, p));
        for text in ["", "x", "9 1", "0 0 0", "3 99999999999999999999999 5", "1 2 3 4 5 6 7"] {
            Progress::from_text(text);
        }
        assert_eq!(Progress::from_text("2 1 750").done(), 0);
    }
}
