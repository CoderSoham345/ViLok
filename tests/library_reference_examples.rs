#![forbid(unsafe_code)]

// Keep runnable Markdown snippets in the two versioned references checked by
// the same interpreter used by the playground, under every feature selection.
fn check_examples(document: &str, expected: &[&str], enabled: bool) {
    // Normalize checkout line endings before identifying fenced blocks.
    let document = document.replace("\r\n", "\n");
    let snippets: Vec<_> = document
        .split("\n```vilok\n")
        .skip(1)
        .map(|block| block.split_once("\n```").expect("unclosed ViLok block").0)
        .collect();
    assert_eq!(snippets.len(), expected.len());
    for (source, expected) in snippets.into_iter().zip(expected) {
        let result = vilok::web::play::run(source, "", 4096);
        assert_eq!(result.ok, enabled, "{source}\n{}", result.message);
        let expected = if enabled { expected } else { "" };
        assert_eq!(result.output, expected.as_bytes(), "{source}");
    }
}

// Git can check out Markdown with CRLF on Windows. Exercise both line
// endings on the same multi-block program documentation, including a
// non-ViLok fence that must not be counted.
#[test]
fn reference_examples_accept_lf_and_crlf() {
    let lf = concat!(
        "Example prose.\n",
        "```vilok\nshow \"café\"\n```\n",
        "```sh\necho ignored\n```\n",
        "```vilok\nshow 2\nshow 3\n```\n",
    );
    let crlf = lf.replace('\n', "\r\n");
    for document in [lf, crlf.as_str()] {
        check_examples(document, &["café\n", "2\n3\n"], true);
    }
}

#[test]
fn approved_reference_examples() {
    check_examples(
        include_str!("../docs/design/pure-library-source.md"),
        &[
            "4\n4\n",
            "4\ntea\n4\nafé\nyes\nyes\nyes\nyes\n3\nempty search\n",
            "tea\nno\n12.5\n2.5\n",
            "12.5\n",
            "2.5\n2\n400\ncm\nlength\n6\nm2\n",
        ],
        cfg!(feature = "candidate-library"),
    );
}

#[test]
fn candidate_reference_examples() {
    check_examples(
        include_str!("../docs/design/library-extension.md"),
        &[
            "",
            "3\n1\n2\n-1\n3\n5\n8\n1.4142\n120\n10\n20\n",
            "6\n6\n2\n1\n3\n0.6666666667\n1\n",
            "cba\nababab\n2\na-b\n3\na++b\n",
        ],
        cfg!(feature = "candidate-library-extended"),
    );
}

// Check every documented JSON parse/format signature, including each nested
// depth. Empty containers deliberately exercise the declared type of a result
// without guessing element kinds from their contents.
#[test]
#[cfg(feature = "candidate-library")]
fn documented_json_signature_patterns_round_trip() {
    for (kind, json_setup, expected) in [
        (
            "text",
            "set encoded to library json.format_text using \"tea\"",
            "\"tea\"",
        ),
        ("number", "set encoded to \"2.5\"", "2.5"),
        ("boolean", "set encoded to \"true\"", "true"),
    ] {
        let shapes = std::iter::once((String::new(), json_setup.to_owned(), expected))
            .chain([
                ("_list".into(), "set encoded to \"[]\"".into(), "[]"),
                ("_dictionary".into(), "set encoded to \"{}\"".into(), "{}"),
            ])
            .chain((2..=16).map(|depth| {
                (
                    format!("_nested_{depth}"),
                    "set encoded to \"[]\"".into(),
                    "[]",
                )
            }));
        for (suffix, setup, expected) in shapes {
            let source = format!(
                "{setup}\nset decoded to library json.parse_{kind}{suffix} using encoded\n\
                 show library json.format_{kind}{suffix} using decoded"
            );
            let result = vilok::web::play::run(&source, "", 4096);
            assert!(result.ok, "{source}\n{}", result.message);
            assert_eq!(
                result.output,
                format!("{expected}\n").as_bytes(),
                "{source}"
            );
        }
    }
}
