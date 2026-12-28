//! Geometry shared by the native qcode wordmark and its interactive pin board.

use rune::{Color, Direction, El, el};

mod geometry;
pub use geometry::*;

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
