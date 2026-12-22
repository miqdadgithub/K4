//! One game: its moves, when it is over, and its file. The file is a PGN, which every chess
//! program reads.
use cozy_chess::util::{display_san_move, parse_san_move};
use cozy_chess::{Board, Color, File, Move, Piece, Square};
use std::fmt::Write;

use crate::engine::{bare, Level};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Won by this colour.
    Mate(Color),
    Resigned(Color),
    Stalemate,
    /// 50 moves without a pawn move or a piece taken.
    Fifty,
    Repeated,
    /// Too few pieces left to win.
    Bare,
}

impl End {
    pub fn winner(self) -> Option<Color> {
        match self {
            End::Mate(c) | End::Resigned(c) => Some(c),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Game {
    /// From the start to now, one more than moves.
    boards: Vec<Board>,
    moves: Vec<(Move, String)>,
    /// Who gave up.
    resigned: Option<Color>,
    /// The owner's side against the Kindle; `None`: two people play.
    pub you: Option<Color>,
    pub level: Level,
    /// Games against the Kindle before this one, and how many the owner won.
    pub before: (u32, u32),
}

impl Default for Game {
    fn default() -> Game {
        Game::new(Some(Color::White), Level::default(), (0, 0))
    }
}

impl Game {
    pub fn new(you: Option<Color>, level: Level, before: (u32, u32)) -> Game {
        Game { boards: vec![Board::default()], moves: Vec::new(), resigned: None, you, level, before }
    }

    /// Starts in the middle of a game.
    pub fn from_board(board: Board, you: Color) -> Game {
        Game { boards: vec![board], ..Game::new(Some(you), Level::default(), (0, 0)) }
    }

    pub fn board(&self) -> &Board {
        &self.boards[self.moves.len()]
    }

    pub fn history(&self) -> &[Board] {
        &self.boards
    }

    /// The moves so far as written down: `Nf3`, `O-O`, `exd5`.
    pub fn names(&self) -> impl ExactSizeIterator<Item = &str> {
        self.moves.iter().map(|m| m.1.as_str())
    }

    /// Something was played and it is not over.
    pub fn running(&self) -> bool {
        !self.moves.is_empty() && self.end().is_none()
    }

    /// Where the last move went from and to.
    pub fn last(&self) -> Option<(Square, Square)> {
        let (m, _) = self.moves.last()?;
        Some((m.from, lands(&self.boards[self.moves.len() - 1], *m)))
    }

    /// The moves of the piece on `from`, with the square each one ends on.
    pub fn moves_from(&self, from: Square) -> Vec<(Square, Move)> {
        let mut out = Vec::new();
        if self.end().is_none() {
            self.board().generate_moves_for(from.bitboard(), |of| {
                out.extend(of.into_iter().map(|m| (lands(self.board(), m), m)));
                false
            });
        }
        out
    }

    /// The pieces that can move, from the first row of the board to the last.
    pub fn movable(&self) -> Vec<Square> {
        let mut out = Vec::new();
        if self.end().is_none() {
            self.board().generate_moves(|of| {
                out.push(of.from);
                false
            });
        }
        out.sort();
        out.dedup();
        out
    }

    /// False if the rules do not allow it.
    pub fn play(&mut self, m: Move) -> bool {
        if self.end().is_some() || !self.board().is_legal(m) {
            return false;
        }
        let name = display_san_move(self.board(), m).to_string();
        let mut next = self.board().clone();
        next.play_unchecked(m);
        self.boards.push(next);
        self.moves.push((m, name));
        true
    }

    /// Back to the owner's last choice (two people: one move back); false if there is none.
    pub fn take_back(&mut self) -> bool {
        if self.resigned.take().is_some() {
            return true;
        }
        // The Kindle's answer goes with it.
        let mine = |n: &usize| self.you.is_none_or(|c| self.boards[*n].side_to_move() == c);
        let Some(n) = (0..self.moves.len()).rev().find(mine) else { return false };
        self.moves.truncate(n);
        self.boards.truncate(n + 1);
        true
    }

    /// The owner gives up; with two people, whose turn it is.
    pub fn resign(&mut self) {
        if self.end().is_none() {
            self.resigned = Some(self.you.unwrap_or(self.board().side_to_move()));
        }
    }

    pub fn end(&self) -> Option<End> {
        if let Some(c) = self.resigned {
            return Some(End::Resigned(!c));
        }
        let b = self.board();
        if !b.generate_moves(|_| true) {
            return Some(if b.checkers().is_empty() { End::Stalemate } else { End::Mate(!b.side_to_move()) });
        }
        let same = || self.boards.iter().filter(|o| o.same_position(b)).count();
        match () {
            _ if bare(b) => Some(End::Bare),
            _ if b.halfmove_clock() >= 100 => Some(End::Fifty),
            _ if b.halfmove_clock() >= 8 && same() >= 3 => Some(End::Repeated),
            _ => None,
        }
    }

    /// Games against the Kindle that are over, and how many the owner won.
    pub fn score(&self) -> (u32, u32) {
        let (played, won) = self.before;
        match (self.you, self.end()) {
            (Some(you), Some(end)) => (played + 1, won + (end.winner() == Some(you)) as u32),
            _ => (played, won),
        }
    }

    pub fn to_text(&self) -> String {
        let name = |c| match self.you {
            Some(you) if you == c => "You",
            Some(_) => "Kindle",
            None => "Friend",
        };
        let result = match self.end() {
            None => "*",
            Some(end) => match end.winner() {
                Some(Color::White) => "1-0",
                Some(Color::Black) => "0-1",
                None => "1/2-1/2",
            },
        };
        let (white, black, (played, won)) = (name(Color::White), name(Color::Black), self.before);
        let level = Level::ALL.iter().position(|&l| l == self.level).unwrap_or(0) + 1;
        let mut out = format!(
            "[Event \"Chess in Revive\"]\n[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"{result}\"]\n[Level \"{level}\"]\n[PlayedBefore \"{played}\"]\n[WonBefore \"{won}\"]\n\n"
        );
        for (n, pair) in self.moves.chunks(2).enumerate() {
            let names: Vec<_> = pair.iter().map(|m| m.1.as_str()).collect();
            let _ = writeln!(out, "{}. {}", n + 1, names.join(" "));
        }
        out + result + "\n"
    }

    /// Reads `to_text`; a file from elsewhere or a damaged one gives the moves up to the
    /// first that makes no sense.
    pub fn from_text(text: &str) -> Game {
        let tag = |name: &str| {
            let of = |l: &'_ str| l.strip_prefix('[')?.strip_prefix(name)?.strip_prefix(" \"")?.strip_suffix("\"]").map(str::to_string);
            text.lines().find_map(|l| of(l.trim())).unwrap_or_default()
        };
        let number = |name| tag(name).parse::<u32>().unwrap_or(0);
        let you = match (tag("White").as_str(), tag("Black").as_str()) {
            (_, "You") => Some(Color::Black),
            (_, "Friend") => None,
            _ => Some(Color::White),
        };
        let level = Level::ALL.get((number("Level") as usize).wrapping_sub(1)).copied().unwrap_or_default();
        let mut game = Game::new(you, level, (number("PlayedBefore"), number("WonBefore")));
        let words = text.lines().filter(|l| !l.starts_with('[')).flat_map(str::split_whitespace);
        for word in words.filter(|w| !w.ends_with('.')) {
            match parse_san_move(game.board(), word) {
                Ok(m) if game.play(m) => {}
                _ => break,
            }
        }
        // Won without a mate on the board: the other side gave up.
        if game.end().is_none() {
            game.resigned = match tag("Result").as_str() {
                "1-0" => Some(Color::Black),
                "0-1" => Some(Color::White),
                _ => None,
            };
        }
        game
    }
}

/// The square a move ends on. The library writes castling as the king taking its own rook.
fn lands(b: &Board, m: Move) -> Square {
    if b.piece_on(m.from) == Some(Piece::King) && b.color_on(m.to) == Some(b.side_to_move()) {
        return Square::new(if m.to.file() > m.from.file() { File::G } else { File::C }, m.to.rank());
    }
    m.to
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plays moves as written down.
    fn played(moves: &str) -> Game {
        let mut g = Game::default();
        for w in moves.split_whitespace() {
            let m = parse_san_move(g.board(), w).unwrap_or_else(|_| panic!("{w}"));
            assert!(g.play(m), "{w}");
        }
        g
    }

    #[test]
    fn castling_lands_next_to_the_rook() {
        let mut g = played("e4 e5 Nf3 Nc6 Bc4 Bc5");
        let king: Vec<_> = g.moves_from(Square::E1).iter().map(|m| m.0).collect();
        assert!(king.contains(&Square::G1) && !king.contains(&Square::H1), "{king:?}");
        let m = g.moves_from(Square::E1).into_iter().find(|m| m.0 == Square::G1).unwrap().1;
        assert!(g.play(m));
        assert_eq!((g.names().last(), g.last()), (Some("O-O"), Some((Square::E1, Square::G1))));
        assert_eq!(g.board().piece_on(Square::F1), Some(Piece::Rook));
    }

    #[test]
    fn knows_every_end() {
        let g = played("f3 e5 g4 Qh4");
        assert_eq!((g.end(), g.score()), (Some(End::Mate(Color::Black)), (1, 0)));
        assert!(g.movable().is_empty() && g.moves_from(Square::E1).is_empty());
        assert_eq!(played("Nf3 Nf6 Ng1 Ng8 Nf3 Nf6 Ng1").end(), None);
        assert_eq!(played("Nf3 Nf6 Ng1 Ng8 Nf3 Nf6 Ng1 Ng8").end(), Some(End::Repeated));
        // The shortest known stalemate.
        let g = played("e3 a5 Qh5 Ra6 Qxa5 h5 h4 Rah6 Qxc7 f6 Qxd7 Kf7 Qxb7 Qd3 Qxb8 Qh7 Qxc8 Kg6 Qe6");
        assert_eq!(g.end(), Some(End::Stalemate));
        let at = |fen: &str| Game { boards: vec![fen.parse().unwrap()], ..Game::default() }.end();
        assert_eq!(at("8/8/3k4/8/8/3KN3/8/8 w - - 0 60"), Some(End::Bare));
        assert_eq!(at("8/8/3k4/8/8/3KR3/8/8 w - - 99 90"), None);
        assert_eq!(at("8/8/3k4/8/8/3KR3/8/8 w - - 100 90"), Some(End::Fifty));
    }

    #[test]
    fn taking_back_gives_the_owner_another_choice() {
        let mut g = played("e4 e5 Nf3");
        assert!(g.take_back());
        assert_eq!(g.names().collect::<Vec<_>>(), ["e4", "e5"], "the Kindle had not answered yet");
        assert!(g.take_back());
        assert_eq!((g.take_back(), g.names().len()), (false, 0));
        // Black: the Kindle's first move stays.
        let mut g = Game { you: Some(Color::Black), ..played("e4 e5 Nf3") };
        assert!(g.take_back());
        assert_eq!((g.take_back(), g.names().collect::<Vec<_>>()), (false, vec!["e4"]));
        let mut g = Game { you: None, ..played("e4 e5") };
        assert!(g.take_back());
        assert_eq!(g.names().len(), 1);
        // Giving up is taken back first.
        g.resign();
        assert_eq!(g.end(), Some(End::Resigned(Color::White)));
        assert!(g.take_back());
        assert_eq!((g.end(), g.names().len()), (None, 1));
    }

    #[test]
    fn the_file_gives_the_same_game_back() {
        // Random games reach promotions, checks and moves that two pieces could make.
        let mut r = 88172645463325252u64;
        for n in 0..60 {
            let mut g = Game::new([Some(Color::White), Some(Color::Black), None][n % 3], Level::ALL[n % 4], (n as u32, 1));
            for _ in 0..n * 5 {
                let mut all = Vec::new();
                for s in g.movable() {
                    all.extend(g.moves_from(s));
                }
                r ^= r << 13;
                r ^= r >> 7;
                r ^= r << 17;
                let Some((_, m)) = all.get(r as usize % all.len().max(1)) else { break };
                assert!(g.play(*m));
            }
            if n % 7 == 0 {
                g.resign();
            }
            assert_eq!(Game::from_text(&g.to_text()), g, "{}", g.to_text());
        }
    }

    #[test]
    fn a_damaged_file_never_stops_it() {
        let text = played("e4 e5 Nf3").to_text();
        for end in 0..text.len() {
            Game::from_text(&text[..end]);
        }
        assert_eq!(Game::from_text(&text.replace("e5", "e9")).names().len(), 1);
        assert_eq!(Game::from_text("\u{0}\u{ffff} [Level \"9\"]\n[Level \"99999999999\"]"), Game::default());
        assert!(!Game::default().running());
        assert!(Game::from_text(&text).running());
    }
}
