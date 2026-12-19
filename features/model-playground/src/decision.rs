//! Compact summaries for both decision response schemas.

use opencode_ui::palette::Pal;
use opencode_ui::widgets::BODY_MED;
use rune::{El, col, el, row, text};
use serde_json::Value;

use crate::view::MONO_SMALL;

pub(crate) fn cards(body: &str, p: &Pal) -> Option<El> {
    let value: Value = serde_json::from_str(body).ok()?;
    let answers: Vec<(&str, &Value)> = if let Some(answers) = value["answers"].as_object() {
        answers
            .iter()
            .map(|(name, answer)| (name.as_str(), answer))
            .collect()
    } else {
        value["data"]["answers"]
            .as_array()?
            .iter()
            .filter_map(|answer| Some((answer["name"].as_str()?, answer)))
            .collect()
    };
    if answers.is_empty() {
        return None;
    }
    let mut list = col().w_full().gap(6.0);
    for (key, answer) in answers {
        let main = match answer["type"].as_str().unwrap_or_default() {
            "noul" | "predicate" => answer["noul"]
                .as_f64()
                .or_else(|| answer["probability"].as_f64())
                .map(|yes| format!("{:.1}% yes", yes * 100.0))
                .unwrap_or_default(),
            "choice" => format!(
                "{}{}",
                label(&answer["choice"]).unwrap_or_else(|| "Choice".into()),
                confidence(answer)
            ),
            "score" => format!("{}{}", score_label(answer), confidence(answer)),
            "error" => answer["message"]
                .as_str()
                .or(answer["reason"].as_str())
                .unwrap_or("Error")
                .to_owned(),
            _ => String::new(),
        };
        let mut card = col()
            .w_full()
            .gap(4.0)
            .px(8.0)
            .py(6.0)
            .radius(6.0)
            .fill(p.standard.surface)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text(key.to_owned())
                            .font(MONO_SMALL)
                            .color(p.muted)
                            .truncate()
                            .grow(1.0)
                            .shrink(),
                    )
                    .child(text(main).font(BODY_MED).color(p.text).shrink()),
            );
        let probabilities = &answer["probabilities"];
        let bars = col().w_full().gap(2.0);
        if let Some(probabilities) = probabilities.as_object() {
            card =
                card.child(bars.children(probabilities.iter().map(|(label, value)| {
                    probability_row(p, label, value.as_f64().unwrap_or(0.0))
                })));
        } else if let Some(probabilities) = probabilities.as_array() {
            card = card.child(bars.children(probabilities.iter().filter_map(|entry| {
                let name = label(&entry["label"]).or_else(|| label(&entry["value"]))?;
                let probability = entry["probability"].as_f64()?;
                Some(probability_row(p, &name, probability))
            })));
        }
        list = list.child(card);
    }
    Some(list)
}

fn label(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        _ => None,
    }
}

fn confidence(answer: &Value) -> String {
    answer["confidence"]
        .as_f64()
        .map(|confidence| format!("  {:.0}% confident", confidence * 100.0))
        .unwrap_or_default()
}

fn score_label(answer: &Value) -> String {
    let score = answer["score"].as_f64().unwrap_or(0.0);
    let level = score.round().max(0.0) as u64;
    let label = answer
        .get("legend")
        .and_then(|legend| legend.get(level.to_string()))
        .and_then(Value::as_str)
        .unwrap_or("Score");
    format!("{score:.2} - {label}")
}

fn probability_row(p: &Pal, label: &str, value: f64) -> El {
    let value = value.clamp(0.0, 1.0) as f32;
    row()
        .w_full()
        .gap(6.0)
        .center_y()
        .child(
            text(label.to_owned())
                .font(MONO_SMALL)
                .color(p.muted)
                .w(120.0)
                .truncate(),
        )
        .child(
            col()
                .w(120.0)
                .h(4.0)
                .radius(2.0)
                .fill(p.border_muted)
                .child(el().h(4.0).w(120.0 * value).radius(2.0).fill(p.info)),
        )
        .child(
            text(format!("{:.1}%", value * 100.0))
                .font(MONO_SMALL)
                .color(p.faint),
        )
}
