//! The UI description of #617: parse, validate, refuse with a typed error.

use serde_json::json;
use stokesforge_extensions::ui::{
    Control, DescribeError, InvalidReason, UiDescription, Widget, UI_VERSION,
};

fn full() -> serde_json::Value {
    json!({
        "version": 1,
        "title": "Smooth",
        "inputs": [{"id": "y", "label": "Curve"}, {"id": "ref", "label": "Reference"}],
        "widgets": [
            {"type": "slider", "id": "width", "label": "Width", "min": 1, "max": 99, "step": 2, "default": 5},
            {"type": "list", "id": "mode", "label": "Mode", "options": ["box", "gauss"], "default": "gauss"},
            {"type": "number", "id": "offset", "label": "Offset", "default": 0.5, "min": -1, "max": 1},
            {"type": "text", "text": "Edges are kept."},
            {"type": "button", "id": "apply", "label": "Apply", "rescale": true}
        ]
    })
}

fn invalid_reason(value: serde_json::Value) -> InvalidReason {
    match UiDescription::parse(&value) {
        Err(DescribeError::Invalid { reason, .. }) => reason,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

/// A one-widget description.
fn with_widget(widget: serde_json::Value) -> serde_json::Value {
    json!({"version": 1, "inputs": [], "widgets": [widget]})
}

#[test]
fn a_full_description_round_trips_through_json() {
    let parsed = UiDescription::parse(&full()).unwrap();
    assert_eq!(parsed.title, "Smooth");
    assert_eq!(parsed.inputs.len(), 2);
    assert_eq!(parsed.widgets.len(), 5);
    assert!(matches!(
        &parsed.widgets[4],
        Widget::Button { rescale: true, .. }
    ));
    assert!(matches!(
        &parsed.widgets[0],
        Widget::Slider { step: Some(s), .. } if *s == 2.0
    ));
    let again = UiDescription::parse(&serde_json::to_value(&parsed).unwrap()).unwrap();
    assert_eq!(again, parsed);
    assert_eq!(parsed.input_index("ref"), Some(1));
    assert_eq!(parsed.input_index("nope"), None);
}

#[test]
fn the_default_settings_are_one_value_per_valued_widget() {
    let parsed = UiDescription::parse(&full()).unwrap();
    let settings = parsed.default_settings();
    assert_eq!(
        serde_json::Value::Object(settings),
        json!({"width": 5.0, "mode": "gauss", "offset": 0.5})
    );
}

#[test]
fn a_description_without_widgets_or_title_is_valid() {
    let parsed = UiDescription::parse(&json!({"version": 1})).unwrap();
    assert!(parsed.widgets.is_empty() && parsed.inputs.is_empty());
}

#[test]
fn an_unknown_widget_type_refuses_the_whole_description() {
    let mut description = full();
    description["widgets"][2] = json!({"type": "knob", "id": "k", "label": "Knob"});
    assert_eq!(
        UiDescription::parse(&description),
        Err(DescribeError::UnknownWidget {
            kind: "knob".into(),
            index: 2
        })
    );
}

#[test]
fn a_newer_version_is_refused_even_if_its_widgets_are_unknown() {
    let description = json!({"version": UI_VERSION + 1, "widgets": [{"type": "knob"}]});
    assert_eq!(
        UiDescription::parse(&description),
        Err(DescribeError::NewerVersion {
            found: UI_VERSION + 1,
            supported: UI_VERSION
        })
    );
}

#[test]
fn a_description_that_is_not_an_object_or_lacks_a_version_is_malformed() {
    for value in [
        json!([]),
        json!({}),
        json!({"version": "1"}),
        json!({"version": 0}),
    ] {
        assert!(
            matches!(invalid_reason_of(&value), Some(InvalidReason::Malformed(_))),
            "{value}"
        );
    }
    // A widget without a type, or a field of the wrong type.
    assert!(matches!(
        invalid_reason(with_widget(json!({"id": "a", "label": "A"}))),
        InvalidReason::Malformed(_)
    ));
    assert!(matches!(
        invalid_reason(with_widget(
            json!({"type": "slider", "id": "a", "label": "A", "min": "x", "max": 1, "default": 0})
        )),
        InvalidReason::Malformed(_)
    ));
}

fn invalid_reason_of(value: &serde_json::Value) -> Option<InvalidReason> {
    match UiDescription::parse(value) {
        Err(DescribeError::Invalid { reason, .. }) => Some(reason),
        _ => None,
    }
}

#[test]
fn an_id_used_twice_is_refused_across_inputs_and_widgets() {
    let mut description = full();
    description["widgets"][0]["id"] = json!("y");
    assert_eq!(
        invalid_reason(description),
        InvalidReason::DuplicateId("y".into())
    );
    let two_buttons = json!({"version": 1, "widgets": [
        {"type": "button", "id": "go", "label": "A"},
        {"type": "button", "id": "go", "label": "B"}]});
    assert_eq!(
        invalid_reason(two_buttons),
        InvalidReason::DuplicateId("go".into())
    );
}

#[test]
fn an_empty_id_or_label_is_refused() {
    assert_eq!(
        invalid_reason(with_widget(
            json!({"type": "button", "id": "", "label": "Go"})
        )),
        InvalidReason::EmptyId
    );
    assert_eq!(
        invalid_reason(with_widget(
            json!({"type": "button", "id": "go", "label": "  "})
        )),
        InvalidReason::EmptyLabel
    );
    assert_eq!(
        invalid_reason(with_widget(json!({"type": "text", "text": ""}))),
        InvalidReason::EmptyLabel
    );
    assert_eq!(
        invalid_reason(json!({"version": 1, "inputs": [{"id": "y", "label": ""}]})),
        InvalidReason::EmptyLabel
    );
}

#[test]
fn a_slider_with_a_wrong_range_step_or_default_is_refused() {
    let slider = |min: f64, max: f64, step: serde_json::Value, default: f64| {
        let mut widget = json!({"type": "slider", "id": "s", "label": "S", "min": min, "max": max, "default": default});
        if !step.is_null() {
            widget["step"] = step;
        }
        with_widget(widget)
    };
    assert_eq!(
        invalid_reason(slider(5.0, 5.0, json!(null), 5.0)),
        InvalidReason::EmptyRange
    );
    assert_eq!(
        invalid_reason(slider(9.0, 1.0, json!(null), 5.0)),
        InvalidReason::EmptyRange
    );
    assert_eq!(
        invalid_reason(slider(0.0, 1.0, json!(null), 2.0)),
        InvalidReason::DefaultOutOfBounds
    );
    assert_eq!(
        invalid_reason(slider(0.0, 1.0, json!(null), -0.1)),
        InvalidReason::DefaultOutOfBounds
    );
    assert_eq!(
        invalid_reason(slider(0.0, 1.0, json!(0.0), 0.5)),
        InvalidReason::BadStep
    );
    assert!(UiDescription::parse(&slider(0.0, 1.0, json!(0.1), 1.0)).is_ok());
}

#[test]
fn a_number_with_bounds_is_checked_like_a_slider() {
    let number = |min: serde_json::Value, max: serde_json::Value, default: f64| {
        let mut widget = json!({"type": "number", "id": "n", "label": "N", "default": default});
        if !min.is_null() {
            widget["min"] = min;
        }
        if !max.is_null() {
            widget["max"] = max;
        }
        with_widget(widget)
    };
    assert_eq!(
        invalid_reason(number(json!(3), json!(3), 3.0)),
        InvalidReason::EmptyRange
    );
    assert_eq!(
        invalid_reason(number(json!(0), json!(1), 5.0)),
        InvalidReason::DefaultOutOfBounds
    );
    assert_eq!(
        invalid_reason(number(json!(0), json!(null), -1.0)),
        InvalidReason::DefaultOutOfBounds
    );
    assert!(UiDescription::parse(&number(json!(null), json!(null), -1e9)).is_ok());
}

#[test]
fn a_description_built_in_code_is_held_to_the_same_finite_rule() {
    // JSON cannot carry NaN, but a description built in code can.
    let mut parsed = UiDescription::parse(&full()).unwrap();
    parsed.widgets[0] = Widget::Slider {
        id: "width".into(),
        label: "Width".into(),
        min: 0.0,
        max: f64::INFINITY,
        step: None,
        default: 1.0,
    };
    assert_eq!(
        parsed.validate(),
        Err(DescribeError::Invalid {
            what: "widgets[0]".into(),
            reason: InvalidReason::NotFinite
        })
    );
    parsed.widgets[0] = Widget::Number {
        id: "width".into(),
        label: "Width".into(),
        default: f64::NAN,
        min: None,
        max: None,
    };
    assert!(matches!(
        parsed.validate(),
        Err(DescribeError::Invalid {
            reason: InvalidReason::NotFinite,
            ..
        })
    ));
}

#[test]
fn a_list_needs_options_a_default_among_them_and_no_repeat() {
    let list = |options: serde_json::Value, default: &str| {
        with_widget(
            json!({"type": "list", "id": "l", "label": "L", "options": options, "default": default}),
        )
    };
    assert_eq!(
        invalid_reason(list(json!([]), "a")),
        InvalidReason::EmptyOptions
    );
    assert_eq!(
        invalid_reason(list(json!(["a", "b"]), "c")),
        InvalidReason::DefaultOutOfBounds
    );
    assert_eq!(
        invalid_reason(list(json!(["a", "a"]), "a")),
        InvalidReason::DuplicateOption("a".into())
    );
    assert!(UiDescription::parse(&list(json!(["a", "b"]), "b")).is_ok());
}

#[test]
fn every_widget_is_read_by_what_it_holds() {
    let parsed = UiDescription::parse(&full()).unwrap();
    let controls: Vec<Control<'_>> = parsed.widgets.iter().map(Widget::control).collect();
    assert_eq!(
        controls[0],
        Control::Range {
            id: "width",
            label: "Width",
            min: 1.0,
            max: 99.0,
            step: Some(2.0),
            default: 5.0
        }
    );
    assert!(
        matches!(&controls[1], Control::Choice { id: "mode", default: "gauss", options, .. } if options.len() == 2)
    );
    assert!(matches!(
        &controls[2],
        Control::Number { id: "offset", min: Some(m), max: Some(x), .. } if *m == -1.0 && *x == 1.0
    ));
    assert_eq!(
        controls[3],
        Control::Note {
            text: "Edges are kept."
        }
    );
    assert_eq!(
        controls[4],
        Control::Press {
            id: "apply",
            label: "Apply",
            rescale: true
        }
    );
}

/// #767: each curve keeps its result unless the extension says otherwise; a
/// value that is not a boolean is refused like any other mistake. Witness:
/// default to `false`, or read the key as any value.
#[test]
fn keep_results_is_a_boolean_that_defaults_to_true() {
    let parse = |value: serde_json::Value| UiDescription::parse(&value);
    assert!(parse(json!({"version": 1})).unwrap().keep_results);
    assert!(
        !parse(json!({"version": 1, "keep_results": false}))
            .unwrap()
            .keep_results
    );
    for wrong in [json!("no"), json!(0), json!(null)] {
        assert!(matches!(
            invalid_reason(json!({"version": 1, "keep_results": wrong})),
            InvalidReason::Malformed(_)
        ));
    }
}

/// #767: an extension asks for the rows it is given to be transposed; a value
/// that is not a boolean is refused like any other mistake. Witness: default
/// to `true`, or read the key as any value.
#[test]
fn transpose_rows_is_a_boolean_that_defaults_to_false() {
    let parse = |value: serde_json::Value| UiDescription::parse(&value);
    assert!(!parse(json!({"version": 1})).unwrap().transpose_rows);
    assert!(
        parse(json!({"version": 1, "transpose_rows": true}))
            .unwrap()
            .transpose_rows
    );
    for wrong in [json!("yes"), json!(1), json!(null)] {
        assert!(matches!(
            invalid_reason(json!({"version": 1, "transpose_rows": wrong})),
            InvalidReason::Malformed(_)
        ));
    }
}
