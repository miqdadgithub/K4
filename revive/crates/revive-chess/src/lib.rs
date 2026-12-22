//! Chess without a screen: a game with its rules and its file (`game`), and the Kindle's
//! moves (`engine`), puzzles (`puzzle`). Where the pieces may go comes from the `cozy-chess` library.
pub mod engine;
pub mod game;
pub mod puzzle;

pub use cozy_chess::{Board, Color, File, Move, Piece, Rank, Square};
pub use engine::{think, Level, Limits};
pub use game::{End, Game};
pub use puzzle::{Progress, Puzzle};
