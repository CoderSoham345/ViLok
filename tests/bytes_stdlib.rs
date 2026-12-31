#![forbid(unsafe_code)]

#[path = "../src/bytes_prototype.rs"]
mod bytes_prototype;
use bytes_prototype::{ByteSeq, ExactDecimal};

#[test]
fn exact_utf8_bytes_round_trip_and_lookup() {
    let text = "A\u{09AC}\u{1F642}";
    let bytes = ByteSeq::from_utf8_text(text, text.len()).unwrap();
    assert_eq!(bytes.byte_len(), 8);
    assert_eq!(bytes.as_slice(), text.as_bytes());
    assert_eq!(bytes.byte_at_one_based(1).unwrap(), b'A');
    assert_eq!(bytes.byte_at_one_based(8).unwrap(), 0x82);
    assert!(bytes.byte_at_one_based(0).is_err());
    assert!(bytes.byte_at_one_based(9).is_err());
    assert_eq!(bytes.to_utf8_text(8).unwrap(), text);
    assert!(bytes.to_utf8_text(7).unwrap_err().message.contains("limit"));
    assert!(ByteSeq::from_utf8_text(text, 7).is_err());
}

#[test]
fn strict_utf8_rejects_malformed_sequences() {
    for hex in ["80", "c080", "eda080", "f4908080", "61e282"] {
        let result = ByteSeq::from_hex(hex, 8).unwrap().to_utf8_text(8);
        assert!(result.unwrap_err().message.contains("Invalid UTF-8"));
    }
    assert!(
        ByteSeq::from_hex("61e282", 3)
            .unwrap()
            .to_utf8_text(3)
            .unwrap_err()
            .message
            .contains("index 2")
    );
}

#[test]
fn hex_has_canonical_output_and_strict_input() {
    let decimal = ByteSeq::from_decimals(&[ExactDecimal::new(25500, 2)], 1).unwrap();
    assert_eq!(decimal.to_hex(2).unwrap(), "ff");
    assert!(ByteSeq::from_decimals(&[ExactDecimal::new(2551, 1)], 1).is_err());
    let all = (0..=255).map(ExactDecimal::integer).collect::<Vec<_>>();
    let bytes = ByteSeq::from_decimals(&all, 256).unwrap();
    let hex = bytes.to_hex(512).unwrap();
    assert_eq!(hex.len(), 512);
    assert!(hex.starts_with("00010203"));
    assert!(hex.ends_with("fcfdfeff"));
    assert_eq!(ByteSeq::from_hex(&hex.to_uppercase(), 256).unwrap(), bytes);
    for bad in ["0", "0x01", "gg", " 0", "00\n0", "\u{00e9}"] {
        assert!(ByteSeq::from_hex(bad, 8).is_err(), "{bad:?}");
    }
    assert!(bytes.to_hex(511).is_err());
    assert!(ByteSeq::from_hex(&hex, 255).is_err());
    assert!(ByteSeq::from_decimals(&all, 255).is_err());
}

#[test]
fn concat_and_slice_are_bounded_and_immutable() {
    let first = ByteSeq::from_hex("00ff", 2).unwrap();
    let second = ByteSeq::from_hex("6162", 2).unwrap();
    let joined = first.concat(&second, 4).unwrap();
    assert_eq!(joined.as_slice(), &[0, 255, 97, 98]);
    assert!(first.concat(&second, 3).is_err());
    assert_eq!(joined.slice(1, 3, 2).unwrap().as_slice(), &[255, 97]);
    assert!(joined.slice(1, 3, 1).is_err());
    assert!(joined.slice(3, 2, 4).is_err());
    assert!(joined.slice(0, 5, 4).is_err());
    assert!(joined.slice(usize::MAX, usize::MAX, 4).is_err());
    assert_eq!(joined.slice(4, 4, 0).unwrap().as_slice(), &[]);
    assert_eq!(first.as_slice(), &[0, 255]);
    assert_eq!(second.as_slice(), &[97, 98]);
}

#[test]
fn empty_inputs_need_no_output_space() {
    let empty = ByteSeq::from_utf8_text("", 0).unwrap();
    assert_eq!(ByteSeq::from_hex("", 0).unwrap(), empty);
    assert_eq!(empty.to_hex(0).unwrap(), "");
    assert_eq!(empty.concat(&empty, 0).unwrap(), empty);
    assert_eq!(empty.slice(0, 0, 0).unwrap(), empty);
    assert_eq!(empty.to_utf8_text(0).unwrap(), "");
}
