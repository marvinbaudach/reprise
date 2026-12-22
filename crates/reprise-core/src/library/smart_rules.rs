//! The typed form of a smart playlist's stored definition: which fields a rule
//! may name, which operators suit each field, and the exact JSON that
//! [`super::playlists::smart_rules_to_sql`] reads. A stored definition that
//! this form cannot hold without loss has no typed form, so an editor never
//! rewrites it.

use serde_json::{json, Value};

/// Sort keys a smart playlist editor offers, all of them known to the query
/// sort whitelist.
pub const SMART_SORT_FIELDS: [&str; 10] = [
    "title",
    "artist",
    "album",
    "genre",
    "year",
    "duration_ms",
    "rating",
    "play_count",
    "last_played_at",
    "added_at",
];

/// The largest track limit an editor offers.
pub const MAX_SMART_LIMIT: u32 = 1_000_000;

/// The highest star rating a track can carry.
const MAX_RATING: i64 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleField {
    Title,
    Artist,
    Album,
    Genre,
    Year,
    Rating,
    PlayCount,
    Duration,
    LastPlayed,
    Added,
}

/// What a field's value is, which decides its operators and its input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Text,
    Number,
    Rating,
    /// Milliseconds.
    Duration,
    /// Unix seconds.
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleOp {
    Is,
    IsNot,
    Contains,
    Greater,
    Less,
    AtLeast,
    AtMost,
    IsSet,
    IsNotSet,
}

impl RuleOp {
    const fn symbol(self) -> &'static str {
        match self {
            Self::Is => "=",
            Self::IsNot => "!=",
            Self::Contains => "contains",
            Self::Greater => ">",
            Self::Less => "<",
            Self::AtLeast => ">=",
            Self::AtMost => "<=",
            Self::IsSet => "not-null",
            Self::IsNotSet => "is-null",
        }
    }

    fn from_symbol(field: RuleField, symbol: &str) -> Option<Self> {
        field
            .operators()
            .iter()
            .copied()
            .find(|op| op.symbol() == symbol)
    }

    #[must_use]
    pub const fn takes_value(self) -> bool {
        !matches!(self, Self::IsSet | Self::IsNotSet)
    }
}

impl RuleField {
    pub const ALL: [Self; 10] = [
        Self::Title,
        Self::Artist,
        Self::Album,
        Self::Genre,
        Self::Year,
        Self::Rating,
        Self::PlayCount,
        Self::Duration,
        Self::LastPlayed,
        Self::Added,
    ];

    /// The `tracks` column, which is also this field's sort key.
    #[must_use]
    pub const fn column(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Artist => "artist",
            Self::Album => "album",
            Self::Genre => "genre",
            Self::Year => "year",
            Self::Rating => "rating",
            Self::PlayCount => "play_count",
            Self::Duration => "duration_ms",
            Self::LastPlayed => "last_played_at",
            Self::Added => "added_at",
        }
    }

    fn from_column(column: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.column() == column)
    }

    #[must_use]
    pub const fn kind(self) -> FieldKind {
        match self {
            Self::Title | Self::Artist | Self::Album | Self::Genre => FieldKind::Text,
            Self::Year | Self::PlayCount => FieldKind::Number,
            Self::Rating => FieldKind::Rating,
            Self::Duration => FieldKind::Duration,
            Self::LastPlayed | Self::Added => FieldKind::Date,
        }
    }

    /// The operators that make sense for this field, the default one first.
    /// Only the two nullable columns offer "is set" and "is not set".
    #[must_use]
    pub const fn operators(self) -> &'static [RuleOp] {
        use RuleOp::{AtLeast, AtMost, Contains, Greater, Is, IsNot, IsNotSet, IsSet, Less};
        match self {
            Self::Title | Self::Artist | Self::Album | Self::Genre => &[Contains, Is, IsNot],
            Self::Year => &[Is, IsNot, AtLeast, AtMost, Greater, Less, IsSet, IsNotSet],
            Self::PlayCount => &[AtLeast, AtMost, Greater, Less, Is, IsNot],
            Self::Rating => &[AtLeast, AtMost, Is, IsNot],
            Self::Duration => &[AtLeast, AtMost, Greater, Less],
            Self::LastPlayed => &[AtLeast, Less, IsSet, IsNotSet],
            Self::Added => &[AtLeast, Less],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleValue {
    Text(String),
    Number(i64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartRule {
    pub field: RuleField,
    pub op: RuleOp,
    /// `None` exactly when the operator takes no value.
    pub value: Option<RuleValue>,
}

impl SmartRule {
    fn from_json(rule: &Value) -> Option<Self> {
        let field = RuleField::from_column(rule.get("field")?.as_str()?)?;
        let op = RuleOp::from_symbol(field, rule.get("op")?.as_str()?)?;
        let value = if op.takes_value() {
            let value = rule.get("value")?;
            Some(match field.kind() {
                FieldKind::Text => RuleValue::Text(value.as_str()?.to_string()),
                kind => {
                    let number = value.as_i64()?;
                    let in_range = match kind {
                        FieldKind::Rating => (0..=MAX_RATING).contains(&number),
                        FieldKind::Duration => number >= 0,
                        FieldKind::Text | FieldKind::Number | FieldKind::Date => true,
                    };
                    RuleValue::Number(in_range.then_some(number)?)
                }
            })
        } else {
            None
        };
        Some(Self { field, op, value })
    }

    fn to_json(&self) -> Value {
        let (field, op) = (self.field.column(), self.op.symbol());
        match &self.value {
            Some(RuleValue::Text(text)) => json!({"field": field, "op": op, "value": text}),
            Some(RuleValue::Number(number)) => {
                json!({"field": field, "op": op, "value": number})
            }
            None => json!({"field": field, "op": op}),
        }
    }
}

/// Rules (all must match), order and optional track limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SmartDefinition {
    pub rules: Vec<SmartRule>,
    /// One of [`SMART_SORT_FIELDS`].
    pub sort_field: &'static str,
    pub descending: bool,
    pub limit: Option<u32>,
}

impl SmartDefinition {
    /// The typed form of a stored row, or `None` when writing that form back
    /// would not say exactly what the row says now.
    #[must_use]
    pub fn from_stored(
        rules_json: &str,
        sort_field: &str,
        sort_dir: &str,
        limit_count: Option<i64>,
    ) -> Option<Self> {
        let stored: Value = if rules_json.trim().is_empty() {
            json!([])
        } else {
            serde_json::from_str(rules_json).ok()?
        };
        let limit = match limit_count {
            None => None,
            Some(limit) => Some(
                u32::try_from(limit)
                    .ok()
                    .filter(|limit| (1..=MAX_SMART_LIMIT).contains(limit))?,
            ),
        };
        let definition = Self {
            rules: stored
                .as_array()?
                .iter()
                .map(SmartRule::from_json)
                .collect::<Option<_>>()?,
            sort_field: SMART_SORT_FIELDS
                .into_iter()
                .find(|&field| field == sort_field)?,
            descending: sort_dir == "desc",
            limit,
        };
        // Anything the typed form does not carry (an extra key, another
        // direction spelling) shows up as a difference here.
        (definition.rules_value() == stored && definition.sort_dir() == sort_dir)
            .then_some(definition)
    }

    fn rules_value(&self) -> Value {
        self.rules.iter().map(SmartRule::to_json).collect()
    }

    #[must_use]
    pub fn rules_json(&self) -> String {
        self.rules_value().to_string()
    }

    #[must_use]
    pub const fn sort_dir(&self) -> &'static str {
        if self.descending {
            "desc"
        } else {
            "asc"
        }
    }
}

#[cfg(test)]
#[path = "smart_rules_tests.rs"]
mod tests;
