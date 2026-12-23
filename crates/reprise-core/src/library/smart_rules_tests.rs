use super::*;
use crate::library::playlists::smart_rules_to_sql;

fn sample_value(field: RuleField, op: RuleOp) -> Option<RuleValue> {
    op.takes_value().then(|| match field.kind() {
        FieldKind::Text => RuleValue::Text("50% _rock_".to_string()),
        _ => RuleValue::Number(3),
    })
}

#[test]
fn every_offered_field_and_operator_is_accepted_by_the_engine_and_round_trips() {
    for field in RuleField::ALL {
        for &op in field.operators() {
            let definition = SmartDefinition {
                rules: vec![SmartRule {
                    field,
                    op,
                    value: sample_value(field, op),
                }],
                sort_field: "title",
                descending: false,
                limit: Some(25),
            };
            let json = definition.rules_json();
            smart_rules_to_sql(&json).unwrap();
            assert_eq!(
                SmartDefinition::from_stored(&json, "title", "asc", Some(25)),
                Some(definition),
                "{json}"
            );
        }
    }
}

#[test]
fn every_offered_sort_field_is_in_the_query_sort_whitelist() {
    for field in SMART_SORT_FIELDS {
        assert!(
            field == "title" || crate::queries::sort_key_columns(field) != ["title"],
            "{field} would silently sort by title"
        );
    }
}

#[test]
fn the_seeded_built_ins_have_a_typed_form() {
    let top_rated = SmartDefinition::from_stored(
        r#"[{"field":"rating","op":">=","value":4}]"#,
        "rating",
        "desc",
        None,
    )
    .unwrap();
    assert_eq!(top_rated.rules[0].field, RuleField::Rating);
    let recently_played = SmartDefinition::from_stored(
        r#"[{"field":"last_played_at","op":"not-null"}]"#,
        "last_played_at",
        "desc",
        Some(50),
    )
    .unwrap();
    assert_eq!(recently_played.rules[0].op, RuleOp::IsSet);
}

#[test]
fn an_empty_rule_list_is_a_definition_without_rules() {
    for stored in ["[]", "", "  "] {
        let definition = SmartDefinition::from_stored(stored, "added_at", "desc", None).unwrap();
        assert!(definition.rules.is_empty(), "{stored:?}");
    }
}

#[test]
fn nav_23_a_definition_that_would_lose_something_has_no_typed_form() {
    let rules = [
        "not json",
        r#"{"field":"title","op":"=","value":"x"}"#,
        r#"[{"field":"path","op":"=","value":"x"}]"#,
        r#"[{"field":"title","op":"like","value":"x"}]"#,
        // The engine ignores unknown keys; rewriting would drop them.
        r#"[{"field":"title","op":"=","value":"x","any":true}]"#,
        r#"[{"field":"title","op":"=","value":3}]"#,
        r#"[{"field":"title","op":">","value":"x"}]"#,
        r#"[{"field":"year","op":"contains","value":"19"}]"#,
        r#"[{"field":"rating","op":">=","value":"4"}]"#,
        r#"[{"field":"rating","op":">=","value":4.5}]"#,
        r#"[{"field":"rating","op":">=","value":9}]"#,
        r#"[{"field":"duration_ms","op":">=","value":-1}]"#,
        r#"[{"field":"added_at","op":"<=","value":5}]"#,
        r#"[{"field":"added_at","op":"is-null"}]"#,
        r#"[{"field":"year","op":"is-null","value":1}]"#,
        r#"[{"field":"year","op":"="}]"#,
    ];
    for stored in rules {
        assert_eq!(
            SmartDefinition::from_stored(stored, "title", "asc", None),
            None,
            "{stored}"
        );
    }
    for (sort_field, sort_dir, limit) in [
        ("track_no", "asc", None),
        ("album_canonical", "asc", None),
        ("title", "DESC", None),
        ("title", "asc", Some(0)),
        ("title", "asc", Some(-1)),
        ("title", "asc", Some(i64::from(MAX_SMART_LIMIT) + 1)),
    ] {
        assert_eq!(
            SmartDefinition::from_stored("[]", sort_field, sort_dir, limit),
            None,
            "{sort_field} {sort_dir} {limit:?}"
        );
    }
}
