#![forbid(unsafe_code)]

#[path = "../src/markup_prototype.rs"]
mod markup_prototype;

use markup_prototype::{
    MarkupErrorKind, MarkupLimits, count_elements, extract_children_texts, extract_element_attrs,
    extract_element_texts, parse_markup,
};

fn default_limits() -> MarkupLimits {
    MarkupLimits::default()
}

#[test]
fn parses_simple_catalog_and_extracts_elements_and_attrs() {
    let xml = r#"<catalog version="1">
        <item id="a1"><title>Tea &amp; Chai</title><price>12.50</price></item>
        <item id="a2"><title>Coffee &lt;Dark&gt;</title><price>20</price><note/></item>
    </catalog>"#;
    let doc = parse_markup(xml, default_limits()).unwrap();
    assert_eq!(doc.root.name, "catalog");
    assert_eq!(count_elements(&doc, "item"), 2);
    assert_eq!(count_elements(&doc, "missing"), 0);
    assert_eq!(
        extract_element_texts(&doc, "title", 1024).unwrap(),
        vec!["Tea & Chai".to_owned(), "Coffee <Dark>".to_owned()]
    );
    assert_eq!(
        extract_element_attrs(&doc, "item", "id", 1024).unwrap(),
        vec!["a1".to_owned(), "a2".to_owned()]
    );
    assert_eq!(
        extract_children_texts(&doc, "item", "price", 1024).unwrap(),
        vec!["12.50".to_owned(), "20".to_owned()]
    );
}

#[test]
fn refuses_dtds_entities_processing_instructions_comments_and_cdata() {
    let l = default_limits();
    for bad in [
        "<!DOCTYPE root SYSTEM \"x.dtd\"><root/>",
        "<!ENTITY x \"boom\"><root/>",
        "<?xml version=\"1.0\"?><root/>",
        "<!-- comment --><root/>",
        "<root><![CDATA[raw]]></root>",
    ] {
        let err = parse_markup(bad, l).unwrap_err();
        assert_eq!(err.kind, MarkupErrorKind::UnsupportedConstruct, "{bad}");
        assert!(!err.is_uncatchable(), "{bad}");
    }
}

#[test]
fn rejects_malformed_markup_duplicate_attrs_and_unknown_entities() {
    let l = default_limits();
    assert_eq!(
        parse_markup("<root></other>", l).unwrap_err().kind,
        MarkupErrorKind::MismatchedTag
    );
    assert_eq!(
        parse_markup("<root a=\"1\" a=\"2\"/>", l).unwrap_err().kind,
        MarkupErrorKind::DuplicateAttribute
    );
    assert_eq!(
        parse_markup("<root>&custom;</root>", l).unwrap_err().kind,
        MarkupErrorKind::InvalidEntity
    );
    assert_eq!(
        parse_markup("<a/><b/>", l).unwrap_err().kind,
        MarkupErrorKind::MalformedMarkup
    );
    assert_eq!(
        parse_markup("", l).unwrap_err().kind,
        MarkupErrorKind::MalformedMarkup
    );
}

#[test]
fn numeric_entities_and_resource_limits_are_enforced() {
    let doc = parse_markup("<root>&#65;&#x20;</root>", default_limits()).unwrap_err();
    assert_eq!(doc.kind, MarkupErrorKind::InvalidEntity);

    let ok = parse_markup("<root>&#65;&#32;ok</root>", default_limits()).unwrap();
    assert_eq!(
        extract_element_texts(&ok, "root", 64).unwrap(),
        vec!["A ok".to_owned()]
    );

    let shallow = MarkupLimits {
        max_depth: 2,
        ..default_limits()
    };
    let err = parse_markup("<a><b><c/></b></a>", shallow).unwrap_err();
    assert_eq!(err.kind, MarkupErrorKind::LimitExceeded);
    assert!(err.is_uncatchable());

    let few_nodes = MarkupLimits {
        max_nodes: 2,
        ..default_limits()
    };
    let err = parse_markup("<a><b/><c/></a>", few_nodes).unwrap_err();
    assert_eq!(err.kind, MarkupErrorKind::LimitExceeded);
    assert!(err.is_uncatchable());

    let tight_output = extract_element_texts(&ok, "root", 2).unwrap_err();
    assert_eq!(tight_output.kind, MarkupErrorKind::LimitExceeded);
    assert!(tight_output.is_uncatchable());
}

#[test]
fn parser_and_traversals_report_work_even_when_refused() {
    use markup_prototype::{
        count_elements_metered, extract_children_texts_metered, extract_element_attrs_metered,
        extract_element_texts_metered, parse_markup_metered,
    };
    let mut parsed = 0;
    let doc = parse_markup_metered(
        "<catalog><item id='a'>tea</item><item id='b'>coffee</item></catalog>",
        default_limits(),
        &mut parsed,
    )
    .unwrap();
    assert!(parsed > 20);
    let mut failed = 0;
    assert!(
        parse_markup_metered("<catalog><item></catalog>", default_limits(), &mut failed).is_err()
    );
    assert!(failed > 0);
    let mut visited = 0;
    assert_eq!(
        count_elements_metered(&doc, "missing", &mut visited, 1000).unwrap(),
        0
    );
    assert!(visited >= 3);
    let mut visited = 0;
    assert!(
        extract_element_attrs_metered(&doc, "item", "missing", 100, &mut visited, 1000)
            .unwrap()
            .is_empty()
    );
    assert!(visited > 3);
    let mut visited = 0;
    assert!(
        extract_element_texts_metered(&doc, "item", 2, &mut visited, 1000)
            .unwrap_err()
            .is_uncatchable()
    );
    assert!(visited > 0);
    let mut visited = 0;
    assert!(
        extract_children_texts_metered(&doc, "catalog", "item", 100, &mut visited, 1)
            .unwrap_err()
            .is_uncatchable()
    );
    assert!(visited > 1);
}
