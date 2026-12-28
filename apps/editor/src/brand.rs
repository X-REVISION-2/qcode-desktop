//! Use Desktop's pin geometry for the empty editor, including the lighter strokes.
#[allow(dead_code)]
mod geometry;

use geometry::{HEIGHT, PIN_INSET, PIN_SIZE, PITCH, WIDTH, pins};
use std::fmt::Write;
use std::sync::LazyLock;

pub static WORDMARK: LazyLock<String> = LazyLock::new(|| {
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {HEIGHT}">"#
    );
    for (x, y, tone) in pins() {
        let x = x as f64 * PITCH + PIN_INSET;
        let y = y as f64 * PITCH + PIN_INSET;
        let opacity = if tone == 1 { 0.35 } else { 1. };
        write!(svg, r#"<rect x="{x:.1}" y="{y:.1}" width="{PIN_SIZE}" height="{PIN_SIZE}" opacity="{opacity}"/>"#).unwrap();
    }
    svg.push_str("</svg>");
    svg
});
