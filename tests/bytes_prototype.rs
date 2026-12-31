#![forbid(unsafe_code)]

#[path = "../src/bytes_prototype.rs"]
mod bytes_prototype;

use bytes_prototype::{ByteSeq, ExactDecimal};

#[test]
fn round_trips_ascii_bengali_and_multibyte_unicode() {
    let samples = ["hello", "বাংলা", "Café ☕"];
    for s in samples {
        let encoded = ByteSeq::from_utf8_text(s, 64).expect("encode succeeds");
        assert_eq!(encoded.byte_len(), s.len());
        let decoded = encoded.to_utf8_text(64).expect("decode succeeds");
        assert_eq!(decoded, s);
    }

    let bangla = "বাংলা";
    let encoded = ByteSeq::from_utf8_text(bangla, 64).expect("encode bengali");
    assert_eq!(bangla.chars().count(), 5);
    assert_eq!(encoded.byte_len(), 15);
}

#[test]
fn handles_empty_data_and_deterministic_one_based_indexing() {
    let empty = ByteSeq::from_utf8_text("", 16).expect("encode empty");
    assert_eq!(empty.byte_len(), 0);
    assert_eq!(empty.to_utf8_text(16).expect("decode empty"), "");
    assert!(empty.byte_at_one_based(1).is_err());

    let hi = ByteSeq::from_utf8_text("hi", 16).expect("encode hi");
    assert_eq!(hi.byte_at_one_based(1).unwrap(), b'h');
    assert_eq!(hi.byte_at_one_based(2).unwrap(), b'i');
    assert!(hi.byte_at_one_based(0).is_err());
    assert!(hi.byte_at_one_based(3).is_err());
}

#[test]
fn accepts_whole_valued_decimals_and_rejects_fractional() {
    let seq = ByteSeq::from_decimals(&[ExactDecimal::new(650, 1), ExactDecimal::new(6600, 2)], 16)
        .unwrap();
    assert_eq!(seq.to_utf8_text(16).unwrap(), "AB");

    let frac = ByteSeq::from_decimals(&[ExactDecimal::new(655, 1)], 16).unwrap_err();
    assert!(frac.message.contains("fractional"));
}

#[test]
fn rejects_invalid_utf8_without_replacement_characters() {
    let lone_continuation = ByteSeq::from_decimals(&[ExactDecimal::integer(0x80)], 16).unwrap();
    let err = lone_continuation.to_utf8_text(16).unwrap_err();
    assert!(err.message.contains("Invalid UTF-8"));

    let truncated = ByteSeq::from_decimals(
        &[ExactDecimal::integer(0xE0), ExactDecimal::integer(0xA6)],
        16,
    )
    .unwrap();
    assert!(truncated.to_utf8_text(16).is_err());
}

#[test]
fn rejects_out_of_range_and_enforces_limits() {
    let neg = ByteSeq::from_decimals(&[ExactDecimal::integer(-1)], 16).unwrap_err();
    assert!(neg.message.contains("out of range"));

    let high = ByteSeq::from_decimals(&[ExactDecimal::integer(256)], 16).unwrap_err();
    assert!(high.message.contains("out of range"));

    let err_enc = ByteSeq::from_utf8_text("hello", 4).unwrap_err();
    assert!(err_enc.message.contains("exceeds limit"));

    let seq = ByteSeq::from_utf8_text("hello", 16).unwrap();
    let err_dec = seq.to_utf8_text(4).unwrap_err();
    assert!(err_dec.message.contains("exceeds limit"));
}

#[test]
fn rejects_excessive_decimal_scale() {
    let err = ByteSeq::from_decimals(&[ExactDecimal::new(65, ExactDecimal::MAX_SCALE + 1)], 16)
        .unwrap_err();
    assert!(err.message.contains("exceeds maximum scale"));
}

#[test]
fn prototype_extended_transforms_share_the_existing_byte_type() {
    let first = ByteSeq::from_utf8_text("A", 1).unwrap();
    let second = ByteSeq::from_hex("42", 1).unwrap();
    let joined = first.concat(&second, 2).unwrap();
    assert_eq!(joined.to_hex(4).unwrap(), "4142");
    assert_eq!(joined.slice(1, 2, 1).unwrap().to_utf8_text(1).unwrap(), "B");
}
