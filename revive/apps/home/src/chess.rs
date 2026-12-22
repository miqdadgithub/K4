//! Chess against the Kindle or a friend, on a sheet like the blueprints.
//!
//! The arrows jump between the pieces that can move, and once one is picked up between the
//! squares it can go to; the page buttons go through all of them. Select picks up and puts
//! down, Back puts the piece back or leaves, Menu has the rest. The Kindle thinks in a thread
//! of its own, so the keys keep working. The game is saved after every move.
//!
//! Puzzles use the same board and keys. The game waits meanwhile.
use ink_ui::{fill, lang::turned, tr, Canvas, Fonts, ListRow, ListView, TextStyle, Weight, ROW_H};
use k4_platform::{GrayFrame, Key, Rect};
use revive_cal::save_file;
use revive_chess::{puzzle, think, Color, End, Game, Level, Limits, Move, Piece, Progress, Puzzle, Square};
use revive_core::{AppAction, Settings};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::blueprint::sheet::{Look, PAPER};
use crate::blueprint::{draw_block, draw_frame, draw_sheet, BLOCK_H, INNER, OUTER, SCREEN};
use crate::menu::{action, Menu, MenuEvent};

/// A square, and the top left corner of the board.
const Q: i32 = 66;
const BOARD: Rect = Rect { x: (SCREEN.w - 8 * Q) / 2, y: 80, w: 8 * Q, h: 8 * Q };
const LOOK: Look = PAPER;
/// How the Kindle looks for a hint, whatever its level.
const HINT: Limits = Limits { depth: 40, time: Duration::from_millis(1500), error: 0 };
/// What a pawn may become.
const BECOMES: [Piece; 4] = [Piece::Queen, Piece::Rook, Piece::Bishop, Piece::Knight];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Continue,
    New,
    Side,
    Against,
    Level,
    Puzzles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Hint,
    TakeBack,
    Turn,
    Resign,
    New,
    Puzzles,
    Answer,
}

enum Over {
    /// `sure`: Resign was chosen once.
    Menu { menu: Menu, sure: bool },
    /// Choosing what a pawn becomes.
    Become { moves: Vec<Move>, at: usize },
}

/// A search in its own thread; dropped, it stops.
struct Thinking {
    answer: Receiver<Option<Move>>,
    stop: Arc<AtomicBool>,
    /// For the owner, not played.
    hint: bool,
}

impl Drop for Thinking {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The puzzle on the board.
struct Riddle {
    puzzle: Puzzle,
    /// Whether the last move was right.
    right: Option<bool>,
    /// The owner looked at the answer.
    told: bool,
}

pub struct Chess {
    file: PathBuf,
    game: Game,
    /// Shown instead of the game and the page with New game.
    riddle: Option<Riddle>,
    progress: Progress,
    /// The page with New game, while it is shown instead of the board.
    start: Option<ListView>,
    /// New game was chosen once while another one is running.
    sure: bool,
    /// What the next game will be.
    next: (Color, bool, Level),
    cursor: Square,
    picked: Option<Square>,
    over: Option<Over>,
    /// Seen from the other side than usual.
    turned: bool,
    thinking: Option<Thinking>,
    message: Option<String>,
    dark: u8,
    /// Every kind of square with every piece on it, drawn once: see `tile`.
    tiles: Vec<GrayFrame>,
}

/// The saved game; a new one if there is none.
fn load(file: &Path) -> Game {
    std::fs::read_to_string(file).map(|t| Game::from_text(&t)).unwrap_or_default()
}

/// A game waits in `file`.
pub fn waits(file: &Path) -> bool {
    load(file).running()
}

/// Where the number of solved puzzles is kept, beside the game.
fn progress_file(file: &Path) -> PathBuf {
    file.with_file_name("chess-puzzles.txt")
}

/// The next or the previous level, around the ends.
fn change_level(l: &mut Level, up: bool) {
    let n = Level::ALL.len();
    *l = Level::ALL[(*l as usize + if up { 1 } else { n - 1 }) % n];
}

fn level_name(l: Level) -> &'static str {
    tr(match l {
        Level::Beginner => "Beginner",
        Level::Easy => "Easy",
        Level::Medium => "Medium",
        Level::Hard => "Hard",
    })
}

fn color_name(c: Color) -> &'static str {
    tr(if c == Color::White { "White" } else { "Black" })
}

fn glyph(p: Piece, c: Color) -> char {
    let i = match p {
        Piece::King => 0,
        Piece::Queen => 1,
        Piece::Rook => 2,
        Piece::Bishop => 3,
        Piece::Knight => 4,
        Piece::Pawn => 5,
    };
    char::from_u32(0x2654 + i + if c == Color::Black { 6 } else { 0 }).unwrap_or('?')
}

/// `Nf3` with a little knight instead of its letter, which is another one in each language.
fn figures(name: &str, c: Color) -> String {
    let figure = |l| match l {
        'K' => glyph(Piece::King, c),
        'Q' => glyph(Piece::Queen, c),
        'R' => glyph(Piece::Rook, c),
        'B' => glyph(Piece::Bishop, c),
        'N' => glyph(Piece::Knight, c),
        l => l,
    };
    name.chars().map(figure).collect()
}

impl Chess {
    /// The board if a game is running, else the page to start one.
    pub fn open(file: PathBuf, settings: &Settings) -> Chess {
        let game = load(&file);
        let progress = std::fs::read_to_string(progress_file(&file)).map(|t| Progress::from_text(&t)).unwrap_or_default();
        let mut chess = Chess {
            file,
            riddle: None,
            progress,
            start: (!game.running()).then(ListView::default),
            sure: false,
            next: (game.you.unwrap_or(Color::White), game.you.is_some(), game.level),
            cursor: Square::E2,
            picked: None,
            over: None,
            turned: false,
            thinking: None,
            message: None,
            dark: settings.text_darkness,
            tiles: Vec::new(),
            game,
        };
        chess.go_on();
        chess
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    pub fn puzzle(&self) -> Option<&Puzzle> {
        self.riddle.as_ref().map(|r| &r.puzzle)
    }

    /// The game that is on the board.
    fn shown(&self) -> &Game {
        self.puzzle().map_or(&self.game, |p| &p.game)
    }

    /// The square under the cursor, and the piece picked up.
    pub fn cursor(&self) -> (Square, Option<Square>) {
        (self.cursor, self.picked)
    }

    fn owners_turn(&self) -> bool {
        if let Some(p) = self.puzzle() {
            return !p.done();
        }
        self.game.end().is_none() && self.game.you.is_none_or(|c| c == self.game.board().side_to_move())
    }

    /// Black below: the owner's side, unless the board was turned.
    fn flipped(&self) -> bool {
        (self.shown().you == Some(Color::Black)) != self.turned
    }

    /// The squares the cursor can stand on.
    fn choices(&self) -> Vec<Square> {
        match self.picked {
            _ if !self.owners_turn() => Vec::new(),
            Some(from) => {
                let mut to: Vec<Square> = self.shown().moves_from(from).into_iter().map(|m| m.0).collect();
                to.sort();
                to.dedup();
                to
            }
            None => self.shown().movable(),
        }
    }

    /// Column and row on the screen.
    fn seen(&self, s: Square) -> (i32, i32) {
        let (f, r) = (s.file() as i32, 7 - s.rank() as i32);
        if self.flipped() { (7 - f, 7 - r) } else { (f, r) }
    }

    /// The cursor to the closest square it can stand on.
    fn settle(&mut self) {
        let (x, y) = self.seen(self.cursor);
        let apart = |s: &Square| {
            let (a, b) = self.seen(*s);
            (a - x).pow(2) + (b - y).pow(2)
        };
        if let Some(s) = self.choices().into_iter().min_by_key(apart) {
            self.cursor = s;
        }
    }

    /// After the game or the page changed: the Kindle thinks if it is its turn.
    fn go_on(&mut self) {
        self.picked = None;
        self.thinking = None;
        self.settle();
        if self.start.is_none() && self.riddle.is_none() && self.game.end().is_none() && !self.owners_turn() {
            self.look(self.game.level.limits(), false);
        }
    }

    fn look(&mut self, limits: Limits, hint: bool) {
        let (send, answer) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (history, told) = (self.game.history().to_vec(), stop.clone());
        let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        std::thread::spawn(move || send.send(think(&history, &limits, seed, &told)));
        self.thinking = Some(Thinking { answer, stop, hint });
    }

    fn save(&mut self) {
        self.check(save_file(&self.file, &self.game.to_text()));
    }

    fn save_progress(&mut self) {
        self.check(save_file(&progress_file(&self.file), &self.progress.to_text()));
    }

    fn check(&mut self, saved: std::io::Result<()>) {
        if let Err(e) = saved {
            self.message = Some(fill("Could not save: {1}", &[&e]));
        }
    }

    /// The first puzzle of the level that is not done.
    fn open_puzzle(&mut self) -> AppAction {
        let puzzle = Puzzle::open(self.progress.level, self.progress.done());
        self.riddle = puzzle.map(|puzzle| Riddle { puzzle, right: None, told: false });
        self.turned = false;
        self.go_on();
        AppAction::Redraw
    }

    fn close_puzzle(&mut self) -> AppAction {
        self.riddle = None;
        self.turned = false;
        self.go_on();
        AppAction::Redraw
    }

    fn try_move(&mut self, m: Move) {
        let Some(r) = &mut self.riddle else { return };
        let right = r.puzzle.play(m);
        r.right = Some(right);
        self.after_try();
        if !right {
            self.cursor = m.from;
        }
    }

    fn after_try(&mut self) {
        if self.puzzle().is_some_and(Puzzle::done) {
            self.progress.count();
            self.save_progress();
        }
        self.go_on();
    }

    fn play(&mut self, m: Move) {
        if self.riddle.is_some() {
            return self.try_move(m);
        }
        if self.game.play(m) {
            self.save();
        }
        self.go_on();
    }

    /// True if the Kindle has found a move.
    pub fn tick(&mut self) -> bool {
        let Some(t) = &self.thinking else { return false };
        let (found, hint) = match t.answer.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => (None, t.hint),
            Ok(m) => (m, t.hint),
        };
        self.thinking = None;
        match found {
            Some(m) if hint => {
                // Picked up for the owner, with the cursor where it should go.
                let to = self.game.moves_from(m.from).into_iter().find(|x| x.1 == m).map(|x| x.0);
                self.picked = to.map(|_| m.from);
                self.cursor = to.unwrap_or(self.cursor);
            }
            Some(m) => self.play(m),
            None => {}
        }
        true
    }

    /// The Kindle is thinking: tick often.
    pub fn busy(&self) -> bool {
        self.thinking.is_some()
    }

    /// `None`: close it.
    pub fn key(&mut self, key: Key) -> Option<AppAction> {
        let had_message = self.message.take().is_some();
        if self.thinking.as_ref().is_some_and(|t| t.hint) {
            self.thinking = None;
        }
        let start = self.start.filter(|_| self.riddle.is_none());
        let done = match (self.over.take(), start) {
            _ if key == Key::Home => return None,
            (Some(Over::Menu { menu, sure }), _) => self.menu_key(menu, sure, key),
            (Some(Over::Become { moves, at }), _) => self.become_key(moves, at, key),
            (None, Some(list)) => return self.start_key(list, key),
            // The board is never mirrored, so on it a key means the way it points.
            (None, None) => match turned(key) {
                Key::Back if self.picked.is_some() => {
                    self.cursor = self.picked.take().unwrap_or(self.cursor);
                    AppAction::RedrawQuiet
                }
                Key::Back if self.riddle.is_some() => self.close_puzzle(),
                Key::Back => return None,
                Key::Menu => {
                    self.over = Some(Over::Menu { menu: Menu::default(), sure: false });
                    AppAction::Redraw
                }
                Key::Select => self.select(),
                key => self.go(key),
            },
        };
        Some(if had_message && done == AppAction::None { AppAction::Redraw } else { done })
    }

    /// The cursor to the next square that way: the closest one, straight ahead before aside.
    fn go(&mut self, key: Key) -> AppAction {
        let choices = self.choices();
        let next = match key {
            Key::RightNext | Key::LeftNext | Key::RightPrev | Key::LeftPrev => {
                let (n, on) = (choices.len(), matches!(key, Key::RightNext | Key::LeftNext));
                let at = choices.iter().position(|&s| s == self.cursor).unwrap_or(0);
                (n > 0).then(|| choices[(at + if on { 1 } else { n - 1 }) % n])
            }
            _ => {
                let (x, y) = self.seen(self.cursor);
                let cost = |s: &Square| {
                    let (dx, dy) = (self.seen(*s).0 - x, self.seen(*s).1 - y);
                    let (ahead, aside) = match key {
                        Key::Left => (-dx, dy.abs()),
                        Key::Right => (dx, dy.abs()),
                        Key::Up => (-dy, dx.abs()),
                        Key::Down => (dy, dx.abs()),
                        _ => return None,
                    };
                    (ahead > 0).then_some(ahead + 2 * aside)
                };
                choices.iter().filter_map(|s| cost(s).map(|c| (c, *s))).min_by_key(|c| c.0).map(|c| c.1)
            }
        };
        match next {
            Some(s) if s != self.cursor => {
                self.cursor = s;
                AppAction::RedrawQuiet
            }
            _ => AppAction::None,
        }
    }

    fn select(&mut self) -> AppAction {
        if self.puzzle().is_some_and(Puzzle::done) {
            return self.open_puzzle();
        }
        if self.shown().end().is_some() {
            return self.open_start();
        }
        if !self.choices().contains(&self.cursor) {
            return AppAction::None;
        }
        let Some(from) = self.picked else {
            self.picked = Some(self.cursor);
            self.settle();
            return AppAction::RedrawQuiet;
        };
        let moves: Vec<Move> = self.shown().moves_from(from).into_iter().filter(|m| m.0 == self.cursor).map(|m| m.1).collect();
        match moves[..] {
            [m] => self.play(m),
            _ => self.over = Some(Over::Become { moves, at: 0 }),
        }
        AppAction::Redraw
    }

    fn become_key(&mut self, moves: Vec<Move>, at: usize, key: Key) -> AppAction {
        let n = BECOMES.len();
        let at = match turned(key) {
            Key::Back | Key::Menu => return AppAction::Redraw,
            Key::Select => {
                if let Some(&m) = moves.iter().find(|m| m.promotion == Some(BECOMES[at])) {
                    self.play(m);
                }
                return AppAction::Redraw;
            }
            Key::Left | Key::Up => (at + n - 1) % n,
            Key::Right | Key::Down => (at + 1) % n,
            _ => at,
        };
        self.over = Some(Over::Become { moves, at });
        AppAction::RedrawQuiet
    }

    fn acts(&self) -> Vec<Act> {
        match self.puzzle() {
            Some(p) if p.done() => return vec![Act::Turn],
            Some(_) => return vec![Act::Hint, Act::Answer, Act::Turn],
            None => {}
        }
        let mut out = vec![Act::TakeBack, Act::Turn];
        if self.game.end().is_none() {
            out.push(Act::Resign);
        }
        if self.owners_turn() {
            out.insert(0, Act::Hint);
        }
        out.extend([Act::New, Act::Puzzles]);
        out
    }

    fn menu_key(&mut self, mut menu: Menu, sure: bool, key: Key) -> AppAction {
        let acts = self.acts();
        let act = match menu.on_key(key, acts.len()) {
            MenuEvent::Closed => return AppAction::Redraw,
            MenuEvent::Chosen(i) => acts[i],
            event => {
                let moved = event == MenuEvent::Moved;
                self.over = Some(Over::Menu { menu, sure: sure && !moved });
                return if moved { AppAction::RedrawQuiet } else { AppAction::None };
            }
        };
        match act {
            Act::Hint => match self.puzzle().and_then(Puzzle::wanted) {
                Some(m) => {
                    self.cursor = m.from;
                    self.picked = Some(m.from);
                    self.settle();
                }
                None => self.look(HINT, true),
            },
            Act::Answer => {
                if let Some(r) = &mut self.riddle {
                    r.puzzle.show();
                    r.told = true;
                }
                self.after_try();
            }
            Act::Puzzles => return self.open_puzzle(),
            Act::TakeBack => {
                self.thinking = None;
                if self.game.take_back() {
                    self.save();
                }
                self.go_on();
            }
            Act::Turn => self.turned = !self.turned,
            Act::Resign if !sure => self.over = Some(Over::Menu { menu, sure: true }),
            Act::Resign => {
                self.game.resign();
                self.save();
                self.go_on();
            }
            Act::New => return self.open_start(),
        }
        AppAction::Redraw
    }

    fn open_start(&mut self) -> AppAction {
        self.start = Some(ListView::default());
        self.sure = false;
        // Stops thinking; it starts again when the board is back.
        self.go_on();
        AppAction::Redraw
    }

    fn start_rows(&self) -> Vec<Start> {
        let mut rows = vec![Start::New, Start::Against];
        if self.game.running() {
            rows.insert(0, Start::Continue);
        }
        if self.next.1 {
            rows.extend([Start::Side, Start::Level]);
        }
        rows.push(Start::Puzzles);
        rows
    }

    fn start_key(&mut self, mut list: ListView, key: Key) -> Option<AppAction> {
        let rows = self.start_rows();
        let row = rows[list.selected.min(rows.len() - 1)];
        let sure = std::mem::take(&mut self.sure);
        let answer = match key {
            Key::Back if self.game.running() => self.show_board(),
            Key::Back => return None,
            Key::Up | Key::Down => {
                let before = list.selected;
                list.move_by(if key == Key::Up { -1 } else { 1 }, rows.len());
                self.start = Some(list);
                if list.selected == before { AppAction::None } else { AppAction::RedrawQuiet }
            }
            Key::Select if row == Start::Continue => self.show_board(),
            Key::Select if row == Start::New && self.game.running() && !sure => {
                self.sure = true;
                AppAction::Redraw
            }
            Key::Select if row == Start::New => {
                let (side, kindle, level) = self.next;
                self.game = Game::new(kindle.then_some(side), level, self.game.score());
                self.turned = false;
                self.cursor = if side == Color::White || !kindle { Square::E2 } else { Square::E7 };
                self.save();
                self.show_board()
            }
            Key::Select if row == Start::Puzzles => {
                self.save_progress();
                self.open_puzzle()
            }
            Key::Select | Key::Right | Key::Left => self.change(row, key != Key::Left),
            _ => AppAction::None,
        };
        Some(if sure && answer == AppAction::None { AppAction::Redraw } else { answer })
    }

    fn change(&mut self, row: Start, up: bool) -> AppAction {
        let (side, kindle, level) = &mut self.next;
        match row {
            Start::Side => *side = !*side,
            Start::Against => *kindle = !*kindle,
            Start::Level => change_level(level, up),
            Start::Puzzles => change_level(&mut self.progress.level, up),
            Start::Continue | Start::New => return AppAction::None,
        }
        AppAction::Redraw
    }

    fn show_board(&mut self) -> AppAction {
        self.start = None;
        self.go_on();
        AppAction::Redraw
    }

    /// The line over the board.
    pub fn status(&self) -> String {
        let game = self.shown();
        let turn = game.board().side_to_move();
        if let Some(r) = self.riddle.as_ref().filter(|r| r.puzzle.done()) {
            return format!("{} · {}", tr(if r.told { "The answer" } else { "Solved" }), tr("Select: next puzzle"));
        }
        if let Some(end) = game.end() {
            let who = match (end.winner(), game.you) {
                (None, _) => "Draw",
                (Some(c), Some(you)) if c == you => "You win",
                (Some(_), Some(_)) => "The Kindle wins",
                (Some(Color::White), None) => "White wins",
                (Some(Color::Black), None) => "Black wins",
            };
            let why = match end {
                End::Mate(_) => "Checkmate",
                End::Resigned(_) => "Resigned",
                End::Stalemate => "Stalemate",
                End::Fifty => "50 moves without progress",
                End::Repeated => "The same position three times",
                End::Bare => "Too few pieces to win",
            };
            return format!("{} · {}", tr(who), tr(why));
        }
        if let Some(piece) = self.picked.and_then(|s| game.board().piece_on(s)) {
            return format!("{} {}", glyph(piece, turn), tr("Where to?"));
        }
        match self.riddle.as_ref().and_then(|r| r.right) {
            Some(true) => return tr("Right. Go on").into(),
            Some(false) => return tr("Not the best move. Try again").into(),
            None => {}
        }
        let text = match game.you.filter(|_| self.riddle.is_none()) {
            _ if self.busy() => return tr("Thinking…").into(),
            Some(_) => tr("Your move"),
            None if turn == Color::White => tr("White to move"),
            None => tr("Black to move"),
        };
        if game.board().checkers().is_empty() { text.into() } else { format!("{text} · {}", tr("Check")) }
    }

    pub fn render(&mut self, c: &mut Canvas, f: &Fonts) {
        let mirrored = std::mem::replace(&mut c.mirrored, false);
        match self.start {
            Some(list) if self.riddle.is_none() => self.draw_start(c, f, list, mirrored),
            _ => {
                if self.tiles.is_empty() {
                    self.tiles = draw_tiles(f, self.dark);
                }
                self.draw_board(c, f);
            }
        }
        c.mirrored = mirrored;
        match &self.over {
            Some(Over::Menu { menu, sure }) => {
                let row = |a: Act| match a {
                    Act::Hint => action("Hint"),
                    Act::TakeBack => action("Take back"),
                    Act::Turn => action("Turn the board"),
                    Act::Resign => action(if *sure { "Resign? Select again to confirm" } else { "Resign" }),
                    Act::New => action("New game"),
                    Act::Puzzles => action("Puzzles"),
                    Act::Answer => action("Show the answer"),
                };
                let rows: Vec<ListRow> = self.acts().into_iter().map(row).collect();
                menu.draw(c, f, Rect { h: INNER.y + INNER.h, ..SCREEN }, &rows, self.dark);
            }
            Some(Over::Become { at, .. }) => self.draw_become(c, *at),
            None => {}
        }
        if let Some(text) = &self.message {
            let card = Rect { x: 40, y: SCREEN.h / 2 - 50, w: SCREEN.w - 80, h: 100 };
            let inner = ink_ui::draw_card(c, card);
            let style = TextStyle { weight: Weight::Bold, size: 20.0, grey: 0 };
            f.draw_fit(c, &style, inner.x, inner.y + inner.h / 2 + 7, inner.w, text, self.dark);
        }
    }

    fn draw_start(&self, c: &mut Canvas, f: &Fonts, mut list: ListView, mirrored: bool) {
        draw_frame(c, f, &LOOK, self.dark);
        let (played, won) = self.game.score();
        let cells = vec![
            (130, tr("PROJECT"), tr("Chess").into()),
            (0, tr("DRAWING"), tr("New game").into()),
            (92, tr("PLAYED"), played.to_string()),
            (92, tr("WON"), won.to_string()),
        ];
        draw_block(c, f, &LOOK, cells, self.dark);
        c.mirrored = mirrored;
        let at = Rect { x: INNER.x + 16, y: INNER.y + 84, w: INNER.w - 32, h: ROW_H * 5 };
        f.draw_fit(c, &TextStyle { weight: Weight::Bold, size: 38.0, grey: 0 }, at.x + 12, INNER.y + 58, at.w - 24, tr("Chess"), self.dark);
        let (side, kindle, level) = self.next;
        let choice = |text: &str| Some(format!("‹ {text} ›"));
        let row = |r: Start| match r {
            Start::Continue => ListRow { detail: Some(tr("Your move").into()), ..action("Continue") },
            Start::New => action(if self.sure { "End this game? Select again to confirm" } else { "New game" }),
            Start::Against => ListRow { detail: choice(if kindle { "Kindle" } else { tr("A friend") }), ..action("Against") },
            Start::Side => ListRow { detail: choice(color_name(side)), ..action("Play as") },
            Start::Level => ListRow { detail: choice(level_name(level)), ..action("Level") },
            Start::Puzzles => {
                let Progress { level, .. } = self.progress;
                ListRow { detail: choice(&format!("{} · {}/{}", level_name(level), self.progress.done(), puzzle::EACH)), ..action("Puzzles") }
            }
        };
        let kinds = self.start_rows();
        let on_puzzles = kinds.get(list.selected) == Some(&Start::Puzzles);
        let rows: Vec<ListRow> = kinds.into_iter().map(row).collect();
        let at = Rect { h: ROW_H * rows.len() as i32, ..at };
        list.draw(c, f, at, &rows, true, self.dark);
        let note = if on_puzzles {
            let (low, high) = puzzle::range(self.progress.level);
            fill("Lichess rating {1} to {2}", &[&low, &high])
        } else if kindle {
            tr(match level {
                Level::Beginner => "Makes many mistakes",
                Level::Easy => "Makes some mistakes",
                Level::Medium => "Looks ahead and makes few mistakes",
                Level::Hard => "Thinks for up to 4 seconds",
            })
            .into()
        } else {
            String::new()
        };
        f.draw_fit(c, &TextStyle { weight: Weight::Regular, size: 19.0, grey: LOOK.soft }, at.x + 24, at.y + at.h + 34, at.w - 48, &note, self.dark);
    }

    fn square(&self, s: Square) -> Rect {
        let (x, y) = self.seen(s);
        Rect { x: BOARD.x + x * Q, y: BOARD.y + y * Q, w: Q, h: Q }
    }

    fn draw_board(&self, c: &mut Canvas, f: &Fonts) {
        let (dark, game) = (self.dark, self.shown());
        let board = game.board();
        draw_sheet(c, &LOOK);
        let bold = |size| TextStyle { weight: Weight::Bold, size, grey: 0 };
        f.draw_fit(c, &bold(26.0), BOARD.x + 4, BOARD.y - 20, BOARD.w - 8, &self.status(), dark);

        let targets = if self.picked.is_some() { self.choices() } else { Vec::new() };
        let last = game.last().filter(|_| self.picked.is_none());
        for s in Square::ALL {
            let r = self.square(s);
            let hatched = (s.file() as i32 + s.rank() as i32) % 2 == 0 && self.picked != Some(s);
            let piece = board.piece_on(s).zip(board.color_on(s));
            c.blit(&self.tiles[tile(piece, hatched)], r.x, r.y);
            if self.picked == Some(s) {
                c.stroke_rect(Rect { x: r.x + 3, y: r.y + 3, w: Q - 6, h: Q - 6 }, 2, 0);
            }
            if last.is_some_and(|(a, b)| a == s || b == s) {
                draw_corners(c, r);
            }
            if targets.contains(&s) {
                match piece {
                    Some(_) => draw_wedges(c, r),
                    None => c.rounded_rect(Rect { x: r.x + Q / 2 - 11, y: r.y + Q / 2 - 11, w: 22, h: 22 }, 11, Some(0), Some((3, 255))),
                }
            }
        }
        c.stroke_rect(Rect { x: BOARD.x - 3, y: BOARD.y - 3, w: BOARD.w + 6, h: BOARD.h + 6 }, 3, 0);
        if self.owners_turn() && !self.busy() {
            let r = self.square(self.cursor);
            c.stroke_rect(r, 8, 255);
            c.stroke_rect(Rect { x: r.x - 1, y: r.y - 1, w: Q + 2, h: Q + 2 }, 7, 0);
        }

        // Rows in the frame, where a drawing has its zones; columns under the board.
        let small = bold(15.0);
        for i in 0..8 {
            let along = BOARD.y + i * Q;
            let (row, column) = if self.flipped() { (i + 1, 7 - i) } else { (8 - i, i) };
            for x in [OUTER.x, INNER.x + INNER.w] {
                c.fill_rect(Rect { x, y: along, w: 16, h: 1 }, 0);
                f.draw(c, &small, x + 4, along + Q / 2 + 5, &row.to_string(), dark);
            }
            let name = char::from(b'a' + column as u8).to_string();
            f.draw(c, &small, BOARD.x + i * Q + Q / 2 - 4, BOARD.y + BOARD.h + 21, &name, dark);
        }
        for x in [OUTER.x, INNER.x + INNER.w] {
            c.fill_rect(Rect { x, y: BOARD.y + BOARD.h, w: 16, h: 1 }, 0);
        }

        let style = TextStyle { weight: Weight::Regular, size: 20.0, grey: 0 };
        let y = BOARD.y + BOARD.h + 56;
        debug_assert!(y + 40 < INNER.y + INNER.h - BLOCK_H);
        if let Some(p) = self.puzzle() {
            let first = game.history()[0].side_to_move();
            let moves: Vec<String> = game.names().enumerate().map(|(n, m)| figures(m, if n % 2 == 0 { first } else { !first })).collect();
            // A whole answer can need both lines.
            let (above, from) = if p.done() { (None, 0) } else { (Some(tr("Find the best move")), moves.len().saturating_sub(6)) };
            if let Some(text) = above {
                f.draw_fit(c, &style, BOARD.x + 4, y, BOARD.w - 8, text, dark);
            }
            for (n, line) in f.wrap(&bold(20.0), &moves[from..].join(" "), BOARD.w - 8, 2).iter().enumerate() {
                f.draw_fit(c, &bold(20.0), BOARD.x + 4, y + 32 * (n as i32 + above.is_some() as i32), BOARD.w - 8, line, dark);
            }
            let cells = vec![
                (130, tr("PROJECT"), tr("Chess").into()),
                (0, tr("DRAWING"), format!("{} · {}", tr("Puzzles"), level_name(p.level))),
                (92, tr("RATING"), p.rating.to_string()),
                (92, tr("SHEET"), (p.number + 1).to_string()),
            ];
            return draw_block(c, f, &LOOK, cells, dark);
        }

        // The last moves, the newest in bold.
        let names: Vec<&str> = game.names().collect();
        let line = |(n, pair): (usize, &[&str])| {
            let white = figures(pair[0], Color::White);
            format!("{}. {white} {}", n + 1, pair.get(1).map(|b| figures(b, Color::Black)).unwrap_or_default())
        };
        let lines: Vec<String> = names.chunks(2).enumerate().map(line).collect();
        let (before, now) = lines.split_at(lines.len().saturating_sub(1));
        f.draw_fit(c, &style, BOARD.x + 4, y, BOARD.w - 8, &before[before.len().saturating_sub(3)..].join("    "), dark);
        f.draw_fit(c, &bold(20.0), BOARD.x + 4, y + 32, BOARD.w - 8, &now.concat(), dark);

        let against = match self.game.you {
            Some(_) => format!("Kindle · {}", level_name(self.game.level)),
            None => tr("A friend").into(),
        };
        let to_move = if self.game.end().is_some() { "—" } else { color_name(board.side_to_move()) };
        let cells = vec![
            (130, tr("PROJECT"), tr("Chess").into()),
            (0, tr("AGAINST"), against),
            (80, tr("MOVE"), board.fullmove_number().to_string()),
            (110, tr("TO MOVE"), to_move.into()),
        ];
        draw_block(c, f, &LOOK, cells, dark);
    }

    /// The four pieces a pawn may become, the chosen one framed.
    fn draw_become(&self, c: &mut Canvas, at: usize) {
        let mirrored = std::mem::replace(&mut c.mirrored, false);
        let w = BECOMES.len() as i32 * (Q + 12);
        let inner = ink_ui::draw_card(c, Rect { x: (SCREEN.w - w - 32) / 2, y: SCREEN.h / 2 - 70, w: w + 32, h: Q + 32 });
        for (i, &p) in BECOMES.iter().enumerate() {
            let r = Rect { x: (SCREEN.w - w) / 2 + 6 + i as i32 * (Q + 12), y: inner.y + (inner.h - Q) / 2, w: Q, h: Q };
            c.blit(&self.tiles[tile(Some((p, self.shown().board().side_to_move())), false)], r.x, r.y);
            if i == at {
                c.stroke_rect(r, 5, 0);
            }
        }
        c.mirrored = mirrored;
    }
}

/// Where a square is in `tiles`.
fn tile(piece: Option<(Piece, Color)>, hatched: bool) -> usize {
    piece.map_or(0, |(p, c)| 1 + p as usize * 2 + c as usize) * 2 + hatched as usize
}

fn draw_tiles(f: &Fonts, dark: u8) -> Vec<GrayFrame> {
    let mut out = Vec::new();
    let pieces = Piece::ALL.into_iter().flat_map(|p| [Color::White, Color::Black].map(|c| Some((p, c))));
    for piece in std::iter::once(None).chain(pieces) {
        for hatched in [false, true] {
            debug_assert_eq!(out.len(), tile(piece, hatched));
            let mut c = Canvas::new(Q as u32, Q as u32);
            if hatched {
                // Like a cut through solid material, and like the diagrams in old chess books.
                for (i, p) in c.frame.pixels.iter_mut().enumerate() {
                    *p = [70, 0, 110, 255][((i as i32 % Q + i as i32 / Q) % 9).min(3) as usize];
                }
            }
            if let Some((p, color)) = piece {
                draw_piece(&mut c, f, p, color, hatched, dark);
            }
            out.push(c.frame);
        }
    }
    out
}

fn draw_piece(c: &mut Canvas, f: &Fonts, p: Piece, color: Color, hatched: bool, dark: u8) {
    const SIZE: f32 = 56.0;
    let mut draw = |g: char, grey: u8, dx: i32, dy: i32| {
        let style = TextStyle { weight: Weight::Regular, size: SIZE, grey };
        let text = g.encode_utf8(&mut [0; 4]).to_string();
        let x = (Q - f.measure(&style, &text)) / 2;
        f.draw(c, &style, x + dx, Q / 2 + 20 + dy, &text, dark);
    };
    if hatched {
        // Its shape in white, a little larger, keeps the lines away from it.
        for (dx, dy) in [(-3, 0), (3, 0), (0, -3), (0, 3), (-2, -2), (2, -2), (-2, 2), (2, 2), (0, 0)] {
            draw(glyph(p, Color::Black), 255, dx, dy);
        }
    }
    draw(glyph(p, color), 0, 0, 0);
}

/// The last move: the corners of its two squares.
fn draw_corners(c: &mut Canvas, r: Rect) {
    let (long, thick, off) = (14, 4, 3);
    for (x, dx) in [(r.x + off, 0), (r.x + r.w - off - long, long - thick)] {
        for (y, dy) in [(r.y + off, 0), (r.y + r.h - off - long, long - thick)] {
            c.fill_rect(Rect { x, y: y + dy, w: long, h: thick }, 0);
            c.fill_rect(Rect { x: x + dx, y, w: thick, h: long }, 0);
        }
    }
}

/// A piece that can be taken: the corners of its square filled.
fn draw_wedges(c: &mut Canvas, r: Rect) {
    for i in 0..18 {
        let w = 18 - i;
        for y in [r.y + i, r.y + r.h - 1 - i] {
            c.fill_rect(Rect { x: r.x, y, w, h: 1 }, 0);
            c.fill_rect(Rect { x: r.x + r.w - w, y, w, h: 1 }, 0);
        }
    }
}
