//! The top-level JSON builder: one row per object field, each with a scalar or JSON value.

use rune::TextEdit;
use serde_json::{Map, Value};

/// The JSON type a builder row's value has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ValueKind {
    #[default]
    String,
    Number,
    Boolean,
    Json,
}

impl ValueKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::String => "String",
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::Json => "JSON",
        }
    }

    pub const fn next(self) -> Self {
        match self {
            Self::String => Self::Number,
            Self::Number => Self::Boolean,
            Self::Boolean => Self::Json,
            Self::Json => Self::String,
        }
    }

    /// The value text a kind starts with when a row changes to it.
    pub fn converted(self, text: &str) -> String {
        match self {
            Self::String => text.to_owned(),
            Self::Number => text
                .trim()
                .parse::<f64>()
                .map_or_else(|_| "0".into(), |n| n.to_string()),
            Self::Boolean => {
                if text.trim() == "false" {
                    "false".into()
                } else {
                    "true".into()
                }
            }
            Self::Json => serde_json::from_str::<Value>(text)
                .map_or_else(|_| "null".into(), |v| v.to_string()),
        }
    }
}

/// One top-level request-body field.
pub struct Field {
    pub key: String,
    pub kind: ValueKind,
    pub value: TextEdit,
}

impl Field {
    fn from_value(key: &str, value: &Value) -> Self {
        let (kind, text) = match value {
            Value::String(s) => (ValueKind::String, s.clone()),
            Value::Number(n) => (ValueKind::Number, n.to_string()),
            Value::Bool(b) => (ValueKind::Boolean, b.to_string()),
            other => (
                ValueKind::Json,
                serde_json::to_string_pretty(other).unwrap_or_else(|_| "null".into()),
            ),
        };
        Self {
            key: key.to_owned(),
            kind,
            value: TextEdit::new(&text),
        }
    }

    pub fn json(&self) -> Result<Value, String> {
        value_of(self.kind, &self.value.text).map_err(|e| format!("{}: {e}", self.key))
    }
}

/// The builder: fields, plus the draft row used to add one.
pub struct Builder {
    pub fields: Vec<Field>,
    pub new_key: TextEdit,
    pub new_value: TextEdit,
    pub new_kind: ValueKind,
    pub error: Option<String>,
    orphan: TextEdit,
}

impl Default for Builder {
    fn default() -> Self {
        Self {
            fields: Vec::new(),
            new_key: TextEdit::new(""),
            new_value: TextEdit::new(""),
            new_kind: ValueKind::default(),
            error: None,
            orphan: TextEdit::new(""),
        }
    }
}

impl Builder {
    pub fn from_text(text: &str) -> Result<Self, String> {
        let value: Value = serde_json::from_str(text).map_err(|e| format!("Invalid JSON: {e}"))?;
        let Value::Object(object) = value else {
            return Err("The request body must be a JSON object.".into());
        };
        Ok(Self {
            fields: object
                .iter()
                .map(|(k, v)| Field::from_value(k, v))
                .collect(),
            ..Self::default()
        })
    }

    pub(crate) fn value(&self) -> Result<Value, String> {
        let mut object = Map::new();
        for field in &self.fields {
            if field.key.trim().is_empty() {
                return Err("A field needs a name.".into());
            }
            if object.contains_key(&field.key) {
                return Err(format!("Duplicate field: {}", field.key));
            }
            object.insert(field.key.clone(), field.json()?);
        }
        Ok(Value::Object(object))
    }

    /// Writes every field into text, or records the first problem and leaves text alone.
    pub fn apply(&mut self, text: &mut String) {
        match self
            .value()
            .and_then(|value| serde_json::to_string_pretty(&value).map_err(|e| e.to_string()))
        {
            Ok(pretty) => {
                *text = pretty;
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
    }

    /// Adds the draft row when its name is new and its value parses.
    pub fn add(&mut self) -> bool {
        let key = self.new_key.text.trim().to_owned();
        if key.is_empty() {
            self.error = Some("A field needs a name.".into());
            return false;
        }
        if self.fields.iter().any(|field| field.key == key) {
            self.error = Some(format!("Duplicate field: {key}"));
            return false;
        }
        if let Err(error) = value_of(self.new_kind, &self.new_value.text) {
            self.error = Some(format!("{key}: {error}"));
            return false;
        }
        self.fields.push(Field {
            key,
            kind: self.new_kind,
            value: TextEdit::new(&self.new_value.text),
        });
        self.new_key = TextEdit::new("");
        self.new_value = TextEdit::new("");
        self.new_kind = ValueKind::default();
        self.new_key.focused = true;
        true
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.fields.len() {
            self.fields.remove(index);
        }
    }

    pub fn field_mut(&mut self, index: usize) -> &mut TextEdit {
        match self.fields.get_mut(index) {
            Some(field) => &mut field.value,
            None => &mut self.orphan,
        }
    }

    pub fn cycle_field_kind(&mut self, index: usize) {
        if let Some(field) = self.fields.get_mut(index) {
            field.kind = field.kind.next();
            field.value.text = field.kind.converted(&field.value.text);
        }
    }

    pub fn cycle_new_kind(&mut self) {
        self.new_kind = self.new_kind.next();
        self.new_value.text = self.new_kind.converted(&self.new_value.text);
    }

    /// Updates a field owned by the model picker while retaining the other edits.
    pub(crate) fn replace(&mut self, key: &str, value: Option<Value>) {
        match (self.fields.iter().position(|field| field.key == key), value) {
            (Some(index), Some(value)) => self.fields[index] = Field::from_value(key, &value),
            (Some(index), None) => self.remove(index),
            (None, Some(value)) => self.fields.push(Field::from_value(key, &value)),
            (None, None) => {}
        }
    }
}

fn value_of(kind: ValueKind, text: &str) -> Result<Value, String> {
    match kind {
        ValueKind::String => Ok(Value::String(text.to_owned())),
        ValueKind::Number => {
            let value: Value =
                serde_json::from_str(text.trim()).map_err(|_| "not a number".to_owned())?;
            value
                .is_number()
                .then_some(value)
                .ok_or_else(|| "not a number".into())
        }
        ValueKind::Boolean => match text.trim() {
            "true" => Ok(Value::Bool(true)),
            "false" => Ok(Value::Bool(false)),
            _ => Err("not true or false".into()),
        },
        ValueKind::Json => {
            serde_json::from_str(text.trim()).map_err(|e| format!("invalid JSON: {e}"))
        }
    }
}
