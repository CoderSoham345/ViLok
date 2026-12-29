#![forbid(unsafe_code)]

#[path = "../src/stdlib_conformance_prototype.rs"]
mod stdlib_conformance_prototype;

use stdlib_conformance_prototype::{
    CalendarDate, ResourceAccountant, ResourceLimits, format_json, parse_json,
};

#[test]
fn json_round_trips_and_unicode_via_existing_prototype() {
    let raw = r#"{"greeting":"नमस्ते","ok":true,"n":42}"#;
    let v1 = parse_json(raw).unwrap();
    let s = format_json(&v1).unwrap();
    let v2 = parse_json(&s).unwrap();
    assert_eq!(v1, v2);
    assert!(parse_json("{bad").is_err());
}

#[test]
fn date_boundaries_and_resource_accounting_via_existing_prototypes() {
    let d1 = CalendarDate::parse_iso("2024-02-29").unwrap();
    assert_eq!(d1.format_iso(), "2024-02-29");
    assert!(CalendarDate::parse_iso("2026-02-29").is_err());
    let d2 = d1.add_days(1).unwrap();
    assert_eq!(d2.format_iso(), "2024-03-01");
    assert_eq!(d1.days_between(d2).unwrap(), 1);
    let mut acc = ResourceAccountant::new(ResourceLimits {
        max_work: 5,
        max_live_bytes: 128,
        max_allocations: 16,
    });
    acc.charge_work(3).unwrap();
    let e = acc.charge_work(3).unwrap_err();
    assert!(e.is_uncatchable());
}

#[test]
fn quoted_unicode_csv_is_encoded_and_decoded_as_data() {
    use stdlib_conformance_prototype::csv_proto::{
        CsvColumnKind, CsvColumnSpec, CsvLimits, CsvSchema, CsvValue, decode_csv, encode_csv,
    };
    let schema = CsvSchema {
        columns: vec![
            CsvColumnSpec {
                name: "note".into(),
                kind: CsvColumnKind::Text,
            },
            CsvColumnSpec {
                name: "cost".into(),
                kind: CsvColumnKind::Decimal,
            },
        ],
    };
    let input = "note,cost\n\"茶, \"\"mint\"\"\nঢাকা\",-2.50";
    let table = decode_csv(input, &schema, CsvLimits::default()).unwrap();
    assert_eq!(table.rows[0][0], CsvValue::Text("茶, \"mint\"\nঢাকা".into()));
    let text = encode_csv(&table, CsvLimits::default()).unwrap();
    assert_eq!(text, input);
    assert_eq!(
        decode_csv(&text, &schema, CsvLimits::default()).unwrap(),
        table
    );
    let short = CsvLimits {
        max_bytes: text.len() - 1,
        ..CsvLimits::default()
    };
    assert!(encode_csv(&table, short).is_err());
    assert!(decode_csv(&text, &schema, short).is_err());
}

#[test]
fn date_year_boundary_is_prototype_only() {
    let end = CalendarDate::parse_iso("2024-12-31").unwrap();
    let next = end.add_days(1).unwrap();
    assert_eq!(next.format_iso(), "2025-01-01");
    assert_eq!(next.days_between(end).unwrap(), -1);
}
