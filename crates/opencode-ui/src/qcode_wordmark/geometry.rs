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
