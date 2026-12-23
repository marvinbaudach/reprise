//! The smart playlist editor's form, without a toolkit: what each rule's value
//! looks like as text, what text is accepted, and when the whole form can be
//! saved.

use reprise_core::format::format_duration;
use reprise_core::library::smart_rules::{
    FieldKind, RuleField, RuleOp, RuleValue, SmartDefinition, SmartRule, MAX_SMART_LIMIT,
};
use reprise_core::time::{self, TimeZone};

const DEFAULT_RATING: &str = "4";
const DEFAULT_PLAY_COUNT: &str = "1";
const DEFAULT_DURATION: &str = "3:00";
const MAX_RATING: i64 = 5;
const SECONDS_PER_MINUTE: i64 = 60;
const MS_PER_SECOND: i64 = 1000;

/// The text a stored value shows as.
fn format_value(kind: FieldKind, value: &RuleValue, zone: &TimeZone) -> String {
    match value {
        RuleValue::Text(text) => text.clone(),
        RuleValue::Number(number) => match kind {
            FieldKind::Duration => format_duration(*number),
            FieldKind::Date => {
                time::local_date_at(zone, *number).map_or_else(String::new, time::date_key)
            }
            FieldKind::Text | FieldKind::Number | FieldKind::Rating => number.to_string(),
        },
    }
}

fn digits(text: &str) -> Option<i64> {
    (!text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// Minutes, `m:ss` or `h:mm:ss`, in milliseconds.
fn parse_duration(text: &str) -> Option<i64> {
    let parts: Vec<i64> = text.split(':').map(digits).collect::<Option<_>>()?;
    let below_sixty = |part: i64| (part < SECONDS_PER_MINUTE).then_some(part);
    let seconds = match parts[..] {
        [minutes] => minutes.checked_mul(SECONDS_PER_MINUTE)?,
        [minutes, seconds] => minutes
            .checked_mul(SECONDS_PER_MINUTE)?
            .checked_add(below_sixty(seconds)?)?,
        [hours, minutes, seconds] => hours
            .checked_mul(SECONDS_PER_MINUTE * SECONDS_PER_MINUTE)?
            .checked_add(below_sixty(minutes)? * SECONDS_PER_MINUTE + below_sixty(seconds)?)?,
        _ => return None,
    };
    seconds.checked_mul(MS_PER_SECOND)
}

/// The value `text` says for a field of `kind`, or `None` when it says none.
fn parse_value(kind: FieldKind, text: &str, zone: &TimeZone) -> Option<RuleValue> {
    if kind == FieldKind::Text {
        return (!text.trim().is_empty()).then(|| RuleValue::Text(text.to_string()));
    }
    let text = text.trim();
    let number = match kind {
        FieldKind::Text => None,
        FieldKind::Number => digits(text),
        FieldKind::Rating => digits(text).filter(|stars| *stars <= MAX_RATING),
        FieldKind::Duration => parse_duration(text),
        FieldKind::Date => {
            time::parse_date_key(text).and_then(|date| time::local_midnight_unix(zone, date))
        }
    }?;
    Some(RuleValue::Number(number))
}

/// One rule row as the user sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleInput {
    pub field: RuleField,
    pub op: RuleOp,
    pub text: String,
    /// The value the row was loaded with. It survives an untouched text even
    /// where the text says less (a date after a time zone change, a duration
    /// with milliseconds).
    pub stored: Option<RuleValue>,
}

impl RuleInput {
    /// A fresh row for `field`: its first operator and a value to start from.
    /// `today` is the local date as `YYYY-MM-DD`.
    #[must_use]
    pub fn new(field: RuleField, today: &str) -> Self {
        let text = match field.kind() {
            FieldKind::Text => String::new(),
            FieldKind::Number if field == RuleField::Year => {
                today.chars().take_while(char::is_ascii_digit).collect()
            }
            FieldKind::Number => DEFAULT_PLAY_COUNT.to_string(),
            FieldKind::Rating => DEFAULT_RATING.to_string(),
            FieldKind::Duration => DEFAULT_DURATION.to_string(),
            FieldKind::Date => today.to_string(),
        };
        Self {
            field,
            op: field.operators()[0],
            text,
            stored: None,
        }
    }

    #[must_use]
    pub fn from_rule(rule: &SmartRule, zone: &TimeZone) -> Self {
        Self {
            field: rule.field,
            op: rule.op,
            text: rule.value.as_ref().map_or_else(String::new, |value| {
                format_value(rule.field.kind(), value, zone)
            }),
            stored: rule.value.clone(),
        }
    }

    /// The rule this row says, or `None` while its value is not usable.
    #[must_use]
    pub fn to_rule(&self, zone: &TimeZone) -> Option<SmartRule> {
        if !self.field.operators().contains(&self.op) {
            return None;
        }
        let value = if self.op.takes_value() {
            let kind = self.field.kind();
            let untouched = self
                .stored
                .as_ref()
                .filter(|stored| format_value(kind, stored, zone) == self.text);
            Some(match untouched {
                Some(stored) => stored.clone(),
                None => parse_value(kind, &self.text, zone)?,
            })
        } else {
            None
        };
        Some(SmartRule {
            field: self.field,
            op: self.op,
            value,
        })
    }
}

/// Why the form cannot be saved yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftError {
    EmptyName,
    /// The index of the first rule whose value is not usable.
    InvalidRule(usize),
}

/// The whole form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub name: String,
    pub rules: Vec<RuleInput>,
    pub sort_field: &'static str,
    pub descending: bool,
    pub limit: Option<u32>,
}

impl Draft {
    #[must_use]
    pub fn from_definition(name: &str, definition: &SmartDefinition, zone: &TimeZone) -> Self {
        Self {
            name: name.to_string(),
            rules: definition
                .rules
                .iter()
                .map(|rule| RuleInput::from_rule(rule, zone))
                .collect(),
            sort_field: definition.sort_field,
            descending: definition.descending,
            limit: definition.limit,
        }
    }

    /// The trimmed name and the definition to store.
    pub fn validate(&self, zone: &TimeZone) -> Result<(String, SmartDefinition), DraftError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(DraftError::EmptyName);
        }
        let rules = self
            .rules
            .iter()
            .enumerate()
            .map(|(index, rule)| rule.to_rule(zone).ok_or(DraftError::InvalidRule(index)))
            .collect::<Result<_, _>>()?;
        Ok((
            name.to_string(),
            SmartDefinition {
                rules,
                sort_field: self.sort_field,
                descending: self.descending,
                limit: self.limit.map(|limit| limit.clamp(1, MAX_SMART_LIMIT)),
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reprise_core::time;

    fn utc() -> TimeZone {
        TimeZone::UTC
    }

    fn day(year: i32, month: u32, day: u32) -> i64 {
        time::local_midnight_unix(&utc(), time::date(year, month, day).unwrap()).unwrap()
    }

    fn input(field: RuleField, op: RuleOp, text: &str) -> RuleInput {
        RuleInput {
            field,
            op,
            text: text.to_string(),
            stored: None,
        }
    }

    fn value_of(field: RuleField, text: &str) -> Option<RuleValue> {
        input(field, field.operators()[0], text)
            .to_rule(&utc())
            .and_then(|rule| rule.value)
    }

    #[test]
    fn a_duration_is_read_as_minutes_or_minutes_and_seconds() {
        let ms = |text| value_of(RuleField::Duration, text);
        assert_eq!(ms("5"), Some(RuleValue::Number(300_000)));
        assert_eq!(ms(" 3:30 "), Some(RuleValue::Number(210_000)));
        assert_eq!(ms("1:02:03"), Some(RuleValue::Number(3_723_000)));
        for bad in ["", "3:60", "1:60:00", "-1", "3:", "a", "1:2:3:4"] {
            assert_eq!(ms(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_date_is_read_as_the_start_of_that_day_in_the_zone() {
        assert_eq!(
            value_of(RuleField::Added, "2026-03-01"),
            Some(RuleValue::Number(day(2026, 3, 1)))
        );
        for bad in ["", "2026-3-1", "2026-02-30", "01.03.2026"] {
            assert_eq!(value_of(RuleField::Added, bad), None, "{bad:?}");
        }
    }

    #[test]
    fn numbers_ratings_and_text_are_validated() {
        assert_eq!(
            value_of(RuleField::Year, "1994"),
            Some(RuleValue::Number(1994))
        );
        assert_eq!(value_of(RuleField::Year, "19x4"), None);
        assert_eq!(value_of(RuleField::PlayCount, "-2"), None);
        assert_eq!(value_of(RuleField::Rating, "5"), Some(RuleValue::Number(5)));
        assert_eq!(value_of(RuleField::Rating, "6"), None);
        assert_eq!(
            value_of(RuleField::Genre, "Rock"),
            Some(RuleValue::Text("Rock".into()))
        );
        assert_eq!(value_of(RuleField::Genre, "  "), None);
    }

    #[test]
    fn a_set_operator_needs_no_value() {
        let rule = input(RuleField::LastPlayed, RuleOp::IsNotSet, "junk")
            .to_rule(&utc())
            .unwrap();
        assert_eq!(rule.value, None);
    }

    #[test]
    fn an_operator_the_field_does_not_offer_is_not_a_rule() {
        assert_eq!(
            input(RuleField::Title, RuleOp::Less, "x").to_rule(&utc()),
            None
        );
    }

    #[test]
    fn an_untouched_row_keeps_a_value_its_text_cannot_say() {
        let zone = utc();
        // Half past one in the morning, and a duration with milliseconds.
        for (field, raw) in [
            (RuleField::Added, day(2026, 3, 1) + 5_400),
            (RuleField::Duration, 210_999),
        ] {
            let rule = SmartRule {
                field,
                op: RuleOp::AtLeast,
                value: Some(RuleValue::Number(raw)),
            };
            let mut row = RuleInput::from_rule(&rule, &zone);
            assert_eq!(row.to_rule(&zone), Some(rule), "{field:?}");
            row.text = if field == RuleField::Added {
                "2026-04-01".into()
            } else {
                "4:00".into()
            };
            assert_ne!(
                row.to_rule(&zone).unwrap().value,
                Some(RuleValue::Number(raw))
            );
        }
    }

    #[test]
    fn fresh_rows_of_every_field_start_usable_or_ask_for_text() {
        for field in RuleField::ALL {
            let row = RuleInput::new(field, "2026-03-01");
            assert_eq!(
                row.to_rule(&utc()).is_some(),
                field.kind() != FieldKind::Text,
                "{field:?}"
            );
        }
    }

    #[test]
    fn a_draft_needs_a_name_and_usable_rules() {
        let mut draft = Draft {
            name: "  ".into(),
            rules: vec![
                input(RuleField::Rating, RuleOp::AtLeast, "4"),
                input(RuleField::Year, RuleOp::Is, "x"),
            ],
            sort_field: "play_count",
            descending: true,
            limit: Some(0),
        };
        assert_eq!(draft.validate(&utc()), Err(DraftError::EmptyName));
        draft.name = " Best ".into();
        assert_eq!(draft.validate(&utc()), Err(DraftError::InvalidRule(1)));
        draft.rules.pop();

        let (name, definition) = draft.validate(&utc()).unwrap();

        assert_eq!(name, "Best");
        assert_eq!(definition.rules.len(), 1);
        assert_eq!(definition.limit, Some(1), "the limit is kept in range");
    }

    #[test]
    fn a_stored_definition_round_trips_through_the_form() {
        let definition = SmartDefinition::from_stored(
            r#"[{"field":"genre","op":"contains","value":"rock"},{"field":"year","op":"is-null"},
                {"field":"added_at","op":"<","value":1772323200}]"#,
            "year",
            "asc",
            Some(7),
        )
        .unwrap();
        let draft = Draft::from_definition("Old", &definition, &utc());
        assert_eq!(draft.validate(&utc()), Ok(("Old".to_string(), definition)));
    }
}
