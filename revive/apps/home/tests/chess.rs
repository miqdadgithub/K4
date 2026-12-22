//! Chess through the whole home screen: opened from Settings, played with the keys, closed.
use ink_ui::Fonts;
use k4_platform::{DeviceStatus, Key, System, WifiState};
use revive_chess::{Color, End, Game, Level, Move, Piece, Puzzle, Square};
use revive_core::{AppAction, Gesture, LocalTime, Paths, Settings};
use revive_home::agenda::Agenda;
use revive_home::chess::{waits, Chess};
use revive_home::shell::Shell;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let root = std::env::temp_dir().join(format!("revive-chess-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        Folder(root)
    }
    fn paths(&self) -> Paths {
        Paths::from_root(Some(&self.0))
    }
    fn file(&self) -> PathBuf {
        self.paths().chess_file()
    }
    /// Writes a game with these moves.
    fn game(&self, you: Option<Color>, moves: &str) -> &Folder {
        let (white, black) = match you {
            Some(Color::White) => ("You", "Kindle"),
            Some(Color::Black) => ("Kindle", "You"),
            None => ("Friend", "Friend"),
        };
        fs::create_dir_all(self.file().parent().unwrap()).unwrap();
        fs::write(self.file(), format!("[White \"{white}\"]\n[Black \"{black}\"]\n[Level \"1\"]\n\n{moves}\n")).unwrap();
        self
    }
    fn open(&self) -> Chess {
        Chess::open(self.file(), &Settings::default())
    }
    fn saved(&self) -> Vec<String> {
        Game::from_text(&fs::read_to_string(self.file()).unwrap()).names().map(String::from).collect()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn keys(c: &mut Chess, keys: &[Key]) {
    for &k in keys {
        assert!(c.key(k).is_some(), "{k:?} closed it");
    }
}

/// Page-forward until the cursor is on `to`.
fn walk(c: &mut Chess, to: Square) {
    for _ in 0..64 {
        if c.cursor().0 == to {
            return;
        }
        keys(c, &[Key::RightNext]);
    }
    panic!("{to} cannot be reached");
}

fn play(c: &mut Chess, from: Square, to: Square) {
    walk(c, from);
    keys(c, &[Key::Select]);
    walk(c, to);
    keys(c, &[Key::Select]);
}

fn wait(c: &mut Chess) {
    let t = Instant::now();
    while c.busy() {
        assert!(t.elapsed() < Duration::from_secs(10));
        c.tick();
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn names(c: &Chess) -> Vec<&str> {
    c.game().names().collect()
}

#[test]
fn from_settings_to_a_first_move_and_back_on_home() {
    let folder = Folder::new("shell");
    let paths = folder.paths();
    let status = DeviceStatus { battery_pct: 50, charging: false, wifi: WifiState::Off };
    let agenda = Agenda::load(&paths).shared();
    let mut shell = Shell::new(Fonts::embedded(), Settings::default(), &[], LocalTime::EPOCH, status, agenda, &paths, System::unavailable());
    let keys = |shell: &mut Shell, keys: &[Key]| {
        for &k in keys {
            shell.on_gesture(Gesture::Tap(k));
            shell.render();
        }
    };
    assert_eq!(shell.on_gesture(Gesture::Tap(Key::Down)), AppAction::None, "nothing on Home to select");
    // Settings, up to Apps (Restart, Turn off, Advanced and About are below it), Chess, New game.
    keys(&mut shell, &[Key::Left, Key::Down]);
    keys(&mut shell, &[Key::Down; 30]);
    keys(&mut shell, &[Key::Up, Key::Up, Key::Up, Key::Up, Key::Select, Key::Select]);
    assert!(!shell.busy(), "the page to start a game");
    keys(&mut shell, &[Key::Select]);
    assert!(shell.repeats(Key::Left));
    // The pawn in front of the king, two squares ahead (the farther of the two).
    keys(&mut shell, &[Key::Select, Key::Up, Key::Select]);
    assert_eq!(folder.saved(), ["e4"]);
    assert!(shell.busy(), "the Kindle thinks");
    let t = Instant::now();
    while shell.busy() && t.elapsed() < Duration::from_secs(10) {
        shell.tick(true);
    }
    assert_eq!(folder.saved().len(), 2);
    keys(&mut shell, &[Key::Home]);
    assert_eq!((shell.selected(), shell.focused()), (0, false));
    // The line on Home opens it again; Back returns to that line.
    keys(&mut shell, &[Key::Down]);
    assert_eq!(shell.on_gesture(Gesture::Tap(Key::Select)), AppAction::Redraw);
    keys(&mut shell, &[Key::Back]);
    assert_eq!((shell.selected(), shell.focused()), (0, true));
    // Given up: the line goes, and with it the only thing to select.
    keys(&mut shell, &[Key::Select, Key::Menu, Key::Down, Key::Down, Key::Down, Key::Select, Key::Select, Key::Back]);
    assert_eq!((shell.focused(), waits(&folder.file())), (false, false));
}

#[test]
fn the_arrows_jump_between_what_can_move_and_where_it_can_go() {
    let folder = Folder::new("arrows");
    let mut c = folder.game(None, "1. e4 e5").open();
    walk(&mut c, Square::G1);
    keys(&mut c, &[Key::Select]);
    assert_eq!(c.cursor().1, Some(Square::G1));
    // The knight's squares: e2, f3, h3.
    let mut seen = vec![c.cursor().0];
    for _ in 0..2 {
        keys(&mut c, &[Key::RightNext]);
        seen.push(c.cursor().0);
    }
    seen.sort();
    assert_eq!(seen, [Square::E2, Square::F3, Square::H3]);
    walk(&mut c, Square::F3);
    keys(&mut c, &[Key::Right]);
    assert_eq!(c.cursor().0, Square::H3);
    keys(&mut c, &[Key::Left]);
    assert_eq!(c.cursor().0, Square::F3);
    // Back puts it back, once more leaves.
    keys(&mut c, &[Key::Back]);
    assert_eq!(c.cursor(), (Square::G1, None));
    assert_eq!(c.key(Key::Back), None);
}

#[test]
fn castles_takes_and_promotes() {
    let folder = Folder::new("moves");
    let mut c = folder.game(None, "1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5").open();
    play(&mut c, Square::E1, Square::G1);
    assert_eq!(names(&c).last(), Some(&"O-O"));
    let mut c = folder.game(None, "1. a4 b5 2. axb5 a6 3. bxa6 Nc6 4. a7 Nb8").open();
    play(&mut c, Square::A7, Square::B8);
    assert_eq!(names(&c).len(), 8, "asks first what the pawn becomes");
    keys(&mut c, &[Key::Back]);
    assert_eq!((names(&c).len(), c.cursor().1), (8, Some(Square::A7)));
    keys(&mut c, &[Key::Select, Key::Right, Key::Right, Key::Right, Key::Select]);
    assert_eq!(names(&c).last(), Some(&"axb8=N"));
    assert_eq!(c.game().board().piece_on(Square::B8), Some(Piece::Knight));
}

#[test]
fn a_hint_is_shown_but_not_played() {
    let folder = Folder::new("hint");
    // White mates with the queen on f7.
    let mut c = folder.game(Some(Color::White), "1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6").open();
    keys(&mut c, &[Key::Menu, Key::Select]);
    wait(&mut c);
    assert_eq!((names(&c).len(), c.cursor()), (6, (Square::F7, Some(Square::H5))));
    keys(&mut c, &[Key::Select]);
    assert_eq!((c.game().end(), c.status().as_str()), (Some(End::Mate(Color::White)), "You win · Checkmate"));
    assert!(!c.busy() && !waits(&folder.file()));
    // The board stays; Select goes on to a new game, which counts this one.
    keys(&mut c, &[Key::Select, Key::Select]);
    assert_eq!((names(&c).len(), c.game().before), (0, (1, 1)));
}

#[test]
fn takes_back_while_the_kindle_thinks_and_goes_on_after_a_restart() {
    let folder = Folder::new("back");
    let mut c = folder.game(Some(Color::White), "1. e4 e5").open();
    play(&mut c, Square::D2, Square::D4);
    assert!(c.busy());
    // Take back is first in the menu: a hint is for the owner's turn only.
    keys(&mut c, &[Key::Menu, Key::Select]);
    assert!(!c.busy());
    assert_eq!((names(&c), folder.saved().len()), (vec!["e4", "e5"], 2));
    play(&mut c, Square::D2, Square::D4);
    drop(c);
    let mut c = folder.open();
    assert!(c.busy(), "it was the Kindle's turn");
    wait(&mut c);
    assert_eq!(folder.saved().len(), 4);
}

#[test]
fn a_new_game_as_black_asks_before_it_ends_the_old_one() {
    let folder = Folder::new("new");
    let mut c = folder.game(Some(Color::White), "1. e4 e5").open();
    // Menu, its last row: New game.
    keys(&mut c, &[Key::Menu, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select]);
    // Continue, New game, Against, Play as, Level.
    keys(&mut c, &[Key::Down, Key::Down, Key::Down, Key::Right, Key::Down, Key::Right]);
    keys(&mut c, &[Key::Up, Key::Up, Key::Up, Key::Select]);
    assert_eq!(folder.saved().len(), 2, "asks first");
    keys(&mut c, &[Key::Select]);
    assert_eq!((c.game().you, c.game().level), (Some(Color::Black), Level::Easy));
    wait(&mut c);
    assert_eq!(names(&c).len(), 1, "White begins");
    assert_eq!(c.status(), "Your move");
    // Black sits below: up is towards White.
    walk(&mut c, Square::E7);
    keys(&mut c, &[Key::Select, Key::Up]);
    assert_eq!(c.cursor().0, Square::E5);
}

/// Plays the move the puzzle asks for.
fn solve_one(c: &mut Chess) {
    let p = c.puzzle().unwrap();
    let m = p.wanted().unwrap();
    let to = p.game.moves_from(m.from).into_iter().find(|x| x.1 == m).unwrap().0;
    play(c, m.from, to);
    let becomes = [Piece::Queen, Piece::Rook, Piece::Bishop, Piece::Knight];
    if let Some(at) = m.promotion.and_then(|p| becomes.iter().position(|&b| b == p)) {
        keys(c, &vec![Key::Right; at]);
        keys(c, &[Key::Select]);
    }
}

#[test]
fn a_puzzle_is_tried_solved_and_counted() {
    let folder = Folder::new("puzzle");
    let mut c = folder.open();
    // New game, Against, Play as, Level, Puzzles. Right and Left change its level.
    keys(&mut c, &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Right, Key::Left, Key::Select]);
    let same = Puzzle::open(Level::Easy, 0).unwrap();
    assert_eq!(c.puzzle().unwrap().game, same.game);
    assert!(!c.busy(), "the Kindle does not play here");
    // Something legal that is not the answer.
    let game = &same.game;
    let wrong: (Square, Move) = game.movable().into_iter().flat_map(|s| game.moves_from(s)).find(|x| x.1.from != same.wanted().unwrap().from).unwrap();
    play(&mut c, wrong.1.from, wrong.0);
    assert_eq!((c.status().as_str(), c.puzzle().unwrap().game.names().len()), ("Not the best move. Try again", 1));
    assert_eq!(c.cursor(), (wrong.1.from, None), "back where it was");
    // The hint picks up the right piece, but does not say where to.
    keys(&mut c, &[Key::Menu, Key::Select]);
    assert_eq!(c.cursor().1, Some(same.wanted().unwrap().from));
    keys(&mut c, &[Key::Back]);
    let count = folder.file().with_file_name("chess-puzzles.txt");
    while !c.puzzle().unwrap().done() {
        solve_one(&mut c);
    }
    assert_eq!(c.status(), "Solved · Select: next puzzle");
    assert_eq!(fs::read_to_string(&count).unwrap(), "2 0 1 0 0\n");
    keys(&mut c, &[Key::Select]);
    assert_eq!(c.puzzle().unwrap().game, Puzzle::open(Level::Easy, 1).unwrap().game);
    // Left in the middle, it is the same one the next time.
    drop(c);
    let mut c = folder.open();
    keys(&mut c, &[Key::Down, Key::Down, Key::Down, Key::Down, Key::Select]);
    assert_eq!(c.puzzle().unwrap().game, Puzzle::open(Level::Easy, 1).unwrap().game);
    keys(&mut c, &[Key::Back]);
    assert!(c.puzzle().is_none());
    assert_eq!(c.key(Key::Back), None, "from the page with New game out of chess");
}

#[test]
fn a_puzzle_in_the_middle_of_a_game_leaves_the_game_alone() {
    let folder = Folder::new("both");
    let mut c = folder.game(Some(Color::White), "1. e4 e5 2. Nf3").open();
    assert!(c.busy());
    // Menu: Take back, Turn the board, Resign, New game, Puzzles.
    keys(&mut c, &[Key::Menu, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select]);
    assert!(c.puzzle().is_some() && !c.busy());
    // Menu: Hint, Show the answer.
    keys(&mut c, &[Key::Menu, Key::Down, Key::Select]);
    assert!(c.puzzle().unwrap().done());
    assert_eq!(c.status(), "The answer · Select: next puzzle");
    keys(&mut c, &[Key::Back]);
    assert_eq!((names(&c), folder.saved().len()), (vec!["e4", "e5", "Nf3"], 3));
    assert!(c.busy(), "the Kindle goes on thinking about the game");
}

#[test]
fn every_screen_can_be_drawn_in_every_state() {
    let folder = Folder::new("draw");
    let fonts = Fonts::embedded();
    let mut canvas = ink_ui::Canvas::new(600, 800);
    for moves in ["", "1. e4", "1. e4 e5 2. Bc4 Nc6 3. Qh5 Nf6 4. Qxf7#", "1. a4 b5 2. axb5 a6 3. bxa6 Nc6 4. a7 Nb8"] {
        for you in [None, Some(Color::White), Some(Color::Black)] {
            let mut c = folder.game(you, moves).open();
            for key in [Key::Select, Key::Menu, Key::Down, Key::Down, Key::Select, Key::Menu, Key::Menu, Key::Select, Key::RightNext, Key::Select] {
                c.render(&mut canvas, &fonts);
                c.key(key);
            }
            // Puzzles are last on the page with New game.
            let mut c = folder.game(you, "").open();
            for key in [Key::Down, Key::Down, Key::Down, Key::Down, Key::Down, Key::Select, Key::Menu, Key::Select, Key::Select, Key::Menu, Key::Down, Key::Select, Key::Select] {
                c.key(key);
                c.render(&mut canvas, &fonts);
            }
            assert!(c.puzzle().is_some());
        }
    }
}
