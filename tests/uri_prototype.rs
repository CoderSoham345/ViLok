#![forbid(unsafe_code)]

#[path = "../src/uri_prototype.rs"]
mod uri_prototype;

use uri_prototype::{
    UriComponents, UriErrorKind, UriLimits, build_query_pairs, build_uri, parse_query_pairs,
    parse_uri, percent_decode, percent_encode,
};

fn default_limits() -> UriLimits {
    UriLimits::default()
}

fn synthetic_uri(scheme: &str, authority: &str, path: &str, query: &str, fragment: &str) -> String {
    let mut s = String::new();
    if !scheme.is_empty() {
        s.push_str(scheme);
        s.push(':');
    }
    if !authority.is_empty() {
        s.push_str("//");
        s.push_str(authority);
    }
    s.push_str(path);
    if !query.is_empty() {
        s.push('?');
        s.push_str(query);
    }
    if !fragment.is_empty() {
        s.push('#');
        s.push_str(fragment);
    }
    s
}

#[test]
fn percent_encode_and_decode_round_trip_utf8_and_plus_literal() {
    let l = default_limits();
    let sample = "café + tea/coffee?a=1&b=2~_- .!";
    let encoded = percent_encode(sample, l).unwrap();
    assert_eq!(
        encoded,
        "caf%C3%A9%20%2B%20tea%2Fcoffee%3Fa%3D1%26b%3D2~_-%20.%21"
    );
    assert_eq!(percent_decode(&encoded, l).unwrap(), sample);
    // Lowercase hex digits are accepted on decode.
    assert_eq!(percent_decode("caf%c3%a9+1", l).unwrap(), "café+1");
    assert_eq!(percent_encode("", l).unwrap(), "");
    assert_eq!(percent_decode("", l).unwrap(), "");
}

#[test]
fn percent_decode_rejects_invalid_sequences_and_controls() {
    let l = default_limits();
    for bad in ["%", "%2", "%ZZ", "%2G", "%FF", "%00", "%0A", "%7F"] {
        let err = percent_decode(bad, l).unwrap_err();
        assert!(!err.is_uncatchable(), "{bad}");
    }
    assert_eq!(
        percent_decode("%FF", l).unwrap_err().kind,
        UriErrorKind::InvalidUtf8
    );
    assert_eq!(
        percent_decode("%00", l).unwrap_err().kind,
        UriErrorKind::ControlCharacter
    );
}

#[test]
fn parse_and_build_hierarchical_uri_components() {
    let l = default_limits();
    let input = synthetic_uri(
        "HTTPS",
        "example.invalid:8443",
        "/docs/index.html",
        "tag=rust&tag=lang",
        "intro",
    );
    let parsed = parse_uri(&input, l).unwrap();
    assert_eq!(parsed.scheme, "https");
    assert_eq!(parsed.authority, "example.invalid:8443");
    assert_eq!(parsed.path, "/docs/index.html");
    assert_eq!(parsed.query, "tag=rust&tag=lang");
    assert_eq!(parsed.fragment, "intro");
    assert_eq!(
        build_uri(&parsed, l).unwrap(),
        synthetic_uri(
            "https",
            "example.invalid:8443",
            "/docs/index.html",
            "tag=rust&tag=lang",
            "intro",
        )
    );

    // Bracketed IPv6 authority is accepted.
    let v6_input = synthetic_uri("http", "[::1]:8080", "/health", "", "");
    let ipv6 = parse_uri(&v6_input, l).unwrap();
    assert_eq!(ipv6.authority, "[::1]:8080");
    assert_eq!(ipv6.path, "/health");

    // Relative path with no scheme or authority.
    let rel = parse_uri("/a/b?x=1", l).unwrap();
    assert_eq!(rel.scheme, "");
    assert_eq!(rel.authority, "");
    assert_eq!(rel.path, "/a/b");
    assert_eq!(rel.query, "x=1");
}

#[test]
fn parse_and_build_reject_credentials_backslashes_and_ambiguity() {
    let l = default_limits();
    let with_creds = synthetic_uri("https", "demo@example.invalid", "/", "", "");
    assert_eq!(
        parse_uri(&with_creds, l).unwrap_err().kind,
        UriErrorKind::CredentialsDisallowed
    );
    let with_slash = synthetic_uri("https", "example.invalid", "\\path", "", "");
    assert_eq!(
        parse_uri(&with_slash, l).unwrap_err().kind,
        UriErrorKind::InvalidComponent
    );
    let bad_scheme = synthetic_uri("1http", "example.invalid", "", "", "");
    assert_eq!(
        parse_uri(&bad_scheme, l).unwrap_err().kind,
        UriErrorKind::InvalidScheme
    );
    assert_eq!(
        build_uri(
            &UriComponents {
                scheme: "https".to_owned(),
                authority: "example.invalid".to_owned(),
                path: "relative/no-slash".to_owned(),
                query: String::new(),
                fragment: String::new(),
            },
            l,
        )
        .unwrap_err()
        .kind,
        UriErrorKind::InvalidComponent
    );
    assert_eq!(
        build_uri(
            &UriComponents {
                scheme: String::new(),
                authority: String::new(),
                path: "//ambiguous".to_owned(),
                query: String::new(),
                fragment: String::new(),
            },
            l,
        )
        .unwrap_err()
        .kind,
        UriErrorKind::InvalidComponent
    );
}

#[test]
fn query_pairs_preserve_order_and_duplicates_and_enforce_limits() {
    let l = default_limits();
    let pairs = parse_query_pairs("tag=vilok&q=caf%C3%A9+tea&tag=safe", l).unwrap();
    assert_eq!(
        pairs,
        vec![
            ("tag".to_owned(), "vilok".to_owned()),
            ("q".to_owned(), "café+tea".to_owned()),
            ("tag".to_owned(), "safe".to_owned()),
        ]
    );
    let built = build_query_pairs(&["tag", "q", "tag"], &["vilok", "café tea", "safe"], l).unwrap();
    assert_eq!(built, "tag=vilok&q=caf%C3%A9%20tea&tag=safe");
    assert_eq!(parse_query_pairs("", l).unwrap(), Vec::new());

    // Empty segments are rejected as ambiguous.
    assert_eq!(
        parse_query_pairs("a=1&&b=2", l).unwrap_err().kind,
        UriErrorKind::AmbiguousQuery
    );
    assert_eq!(
        parse_query_pairs("a=1&", l).unwrap_err().kind,
        UriErrorKind::AmbiguousQuery
    );
    // Mismatched lengths are rejected.
    assert_eq!(
        build_query_pairs(&["a", "b"], &["1"], l).unwrap_err().kind,
        UriErrorKind::AmbiguousQuery
    );
    // Tight byte and pair bounds are uncatchable.
    let tight = UriLimits {
        max_bytes: 4,
        max_query_pairs: 1,
    };
    let err = percent_encode("a b", tight).unwrap_err();
    assert_eq!(err.kind, UriErrorKind::LimitExceeded);
    assert!(err.is_uncatchable());
    let err = parse_query_pairs(
        "a=1&b=2",
        UriLimits {
            max_bytes: 64,
            max_query_pairs: 1,
        },
    )
    .unwrap_err();
    assert!(err.is_uncatchable());
}
