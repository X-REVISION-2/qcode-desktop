//! Geometry shared by the native qcode wordmark and its interactive pin board.

use rune::{Color, Direction, El, el};

const GRID: [&str; 14] = [
    "..........................................33............",
    "..........................................33............",
    "33333333....33333333....33333333....33333333....33333333",
    "33333333....33333333....33333333....33333333....33333333",
    "33....33....33..........33....33....33....33....33....33",
    "33....33....33..........33....33....33....33....33....33",
    "33111133....33111111....33111133....33111133....33333333",
    "33111133....33111111....33111133....33111133....33333333",
    "33111133....33111111....33111133....33111133....33111111",
    "33111133....33111111....33111133....33111133....33111111",
    "33333333....33333333....33333333....33333333....33333333",
    "33333333....33333333....33333333....33333333....33333333",
    "......33................................................",
    "......33................................................",
];

pub const COLUMNS: usize = GRID[0].len();
pub const ROWS: usize = GRID.len();
pub const PITCH: f64 = 3.0;
pub const WIDTH: f64 = COLUMNS as f64 * PITCH;
pub const HEIGHT: f64 = ROWS as f64 * PITCH;
pub const LETTERS: usize = 5;
const LETTER_COLUMNS: usize = 12;
pub const ADVANCE: f64 = LETTER_COLUMNS as f64 * PITCH;
pub const FINAL_LETTER: f64 = (LETTERS - 1) as f64 * ADVANCE;
pub const STARTER_COLUMN: usize = COLUMNS - 3;
pub const PIN_INSET: f64 = 0.6;
pub const PIN_SIZE: f64 = PITCH - 2.0 * PIN_INSET;

pub fn pins() -> impl Iterator<Item = (usize, usize, u8)> {
    GRID.iter().enumerate().flat_map(|(row, cells)| {
        cells
            .bytes()
            .enumerate()
            .filter(|&(_, pin)| pin != b'.')
            .map(move |(column, pin)| (column, row, pin - b'0'))
    })
}

pub fn letter(column: usize) -> usize {
    column / LETTER_COLUMNS
}

pub fn view(k: f32, stem: Color, weak: Color, opacity: impl Fn(usize) -> f32) -> El {
    let mut logo = el()
        .size(WIDTH as f32 * k, HEIGHT as f32 * k)
        .dir(Direction::Ltr);
    for (column, row, pin) in pins() {
        let color = if pin == 1 { weak } else { stem };
        logo = logo.child(
            el().absolute(
                (column as f64 * PITCH + PIN_INSET) as f32 * k,
                (row as f64 * PITCH + PIN_INSET) as f32 * k,
            )
            .size(PIN_SIZE as f32 * k, PIN_SIZE as f32 * k)
            .fill(color.alpha(color.a * opacity(column))),
        );
    }
    logo
}
