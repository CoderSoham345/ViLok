#![forbid(unsafe_code)]

// This is a test of the shipped declarative catalog, not a VS Code snippet
// engine. Unsupported editor constructs must be classified and implemented
// deliberately rather than silently producing a different program.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

use vilok::{
    budget::DEFAULT_SOURCE_BYTES,
    json_prototype::{JsonVal, parse_json},
};

const CATALOG: &str = include_str!("../editors/vscode/snippets/vilok.json");

// Each (name, prefix, context) entry is explicitly reviewed against the
// approved language guide. The three fragments that intentionally refer to
// an existing variable get only the declaration needed to check them.
type Case = (&'static str, &'static str, &'static str);
const APPROVED: &[Case] = &[
    ("Hello World", "hello", ""),
    ("Show Text or Value", "show", ""),
    ("Set Variable", "set", ""),
    ("Change Variable by Adding", "change", "set price to 20\n"),
    ("Ask for Text", "asktext", ""),
    ("Ask for Number", "asknum", ""),
    ("If Block", "if", "set answer to 15\n"),
    ("If Otherwise Block", "ifelse", "set answer to 15\n"),
    ("Repeat Loop", "repeat", ""),
    ("Counter Loop", "counter", ""),
    ("Running Total", "total", ""),
    ("Simple Interactive Program", "program", ""),
];
// There are no candidate snippets in the current catalog. Add future
// candidates here explicitly, never to the approved group by default.
const CANDIDATES: &[Case] = &[];

#[derive(Clone, Copy, Debug)]
enum Piece<'a> {
    Text(&'a str),
    Stop(u32, Option<&'a str>),
}

fn stop_number(raw: &str) -> Result<u32, String> {
    if raw.is_empty() || !raw.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!("Unsupported tab stop: {raw:?}"));
    }
    raw.parse()
        .map_err(|_| format!("Invalid tab stop number: {raw:?}"))
}

fn expand(body: &str) -> Result<String, String> {
    if body.contains('\\') {
        return Err("Escaped snippet constructs are not supported by this test.".into());
    }
    let mut remaining = body;
    let mut pieces = Vec::new();
    while let Some((text, after)) = remaining.split_once('$') {
        pieces.push(Piece::Text(text));
        if let Some(braced) = after.strip_prefix('{') {
            let (stop, tail) = braced.split_once('}').ok_or("Unclosed braced tab stop.")?;
            let (raw, default) = match stop.split_once(':') {
                Some((raw, default)) => (raw, Some(default)),
                None => (stop, None),
            };
            if default.is_some_and(|text| text.contains('$') || text.contains('{')) {
                return Err("Nested tab stop defaults are not supported.".into());
            }
            pieces.push(Piece::Stop(stop_number(raw)?, default));
            remaining = tail;
        } else {
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            pieces.push(Piece::Stop(stop_number(&after[..digits])?, None));
            remaining = &after[digits..];
        }
    }
    pieces.push(Piece::Text(remaining));

    // Gather defaults across the whole fragment before replacing mirrors,
    // including references in earlier lines. Conflicting defaults fail
    // rather than accidentally checking source different from the editor.
    let mut defaults = BTreeMap::new();
    for piece in &pieces {
        if let Piece::Stop(id, Some(default)) = *piece
            && defaults
                .insert(id, default)
                .is_some_and(|previous| previous != default)
        {
            return Err(format!("Conflicting defaults for tab stop {id}."));
        }
    }

    let mut expanded = String::new();
    for piece in pieces {
        let text = match piece {
            Piece::Text(text) => text,
            Piece::Stop(id, _) => match defaults.get(&id) {
                Some(default) => *default,
                // A bare final stop is a cursor position, not source text.
                None if id == 0 => "",
                None => return Err(format!("Tab stop {id} has no deterministic default.")),
            },
        };
        if text.len() > DEFAULT_SOURCE_BYTES.saturating_sub(expanded.len()) {
            return Err("Expanded snippet exceeds the checker source byte limit.".into());
        }
        expanded.push_str(text);
    }
    Ok(expanded)
}

#[derive(Debug)]
struct Snippet {
    name: String,
    prefix: String,
    source: String,
}

#[derive(Debug, Default)]
struct Groups {
    approved: Vec<Snippet>,
    candidates: Vec<Snippet>,
}

fn prepare_catalog(json: &str, approved: &[Case], candidates: &[Case]) -> Result<Groups, String> {
    // Reuse the existing strict, bounded, dependency-free JSON parser.
    // It rejects malformed JSON and duplicate object keys.
    let JsonVal::Record(entries) = parse_json(json).map_err(|error| error.message)? else {
        return Err("Snippet catalog must be a JSON object.".into());
    };
    if entries.is_empty() {
        return Err("Snippet catalog must not be empty.".into());
    }
    // Every (name, prefix) pair must appear at most once within each
    // approval group. Otherwise find() would silently pick its first context.
    for (group, cases) in [("approved", approved), ("candidate", candidates)] {
        let mut seen = BTreeSet::new();
        for &(name, prefix, _) in cases {
            if !seen.insert((name, prefix)) {
                return Err(format!(
                    "{name} ({prefix}): duplicate {group} classification."
                ));
            }
        }
    }
    let mut groups = Groups::default();
    let mut prefixes = BTreeSet::new();

    for (name, entry) in entries {
        let JsonVal::Record(fields) = entry else {
            return Err(format!("{name}: expected a snippet object."));
        };
        let Some(JsonVal::Text(prefix)) = fields.get("prefix") else {
            return Err(format!("{name}: expected one text prefix."));
        };
        if prefix.trim().is_empty() || !prefixes.insert(prefix.clone()) {
            return Err(format!("{name}: empty or duplicate prefix {prefix:?}."));
        }
        if fields
            .keys()
            .any(|key| !matches!(key.as_str(), "prefix" | "body" | "description"))
        {
            return Err(format!("{name}: unsupported snippet metadata."));
        }
        if fields
            .get("description")
            .is_some_and(|value| !matches!(value, JsonVal::Text(_)))
        {
            return Err(format!("{name}: description must be text."));
        }

        let body = match fields.get("body") {
            Some(JsonVal::Text(body)) => body.clone(),
            Some(JsonVal::List(lines)) => lines
                .iter()
                .map(|line| match line {
                    JsonVal::Text(text) => Ok(text.as_str()),
                    _ => Err(format!("{name}: each body line must be text.")),
                })
                .collect::<Result<Vec<_>, _>>()?
                .join("\n"),
            _ => return Err(format!("{name}: expected a text body or text lines.")),
        };

        let approved_case = approved
            .iter()
            .find(|case| case.0 == name.as_str() && case.1 == prefix.as_str());
        let candidate_case = candidates
            .iter()
            .find(|case| case.0 == name.as_str() && case.1 == prefix.as_str());
        let (case, group) = match (approved_case, candidate_case) {
            (Some(case), None) => (case, &mut groups.approved),
            (None, Some(case)) => (case, &mut groups.candidates),
            (None, None) => return Err(format!("{name} ({prefix}): unclassified snippet.")),
            (Some(_), Some(_)) => {
                return Err(format!("{name} ({prefix}): conflicting classifications."));
            }
        };
        let expanded = expand(&body).map_err(|error| format!("{name}: {error}"))?;
        if expanded.trim().is_empty() {
            return Err(format!("{name}: empty expanded body."));
        }
        if expanded.len() + case.2.len() + 1 > DEFAULT_SOURCE_BYTES {
            return Err(format!(
                "{name}: snippet with context exceeds the checker source byte limit."
            ));
        }
        group.push(Snippet {
            name,
            prefix: prefix.clone(),
            source: format!("{}{expanded}\n", case.2),
        });
    }

    for &(name, prefix, _) in approved.iter().chain(candidates) {
        if !groups
            .approved
            .iter()
            .chain(&groups.candidates)
            .any(|snippet| snippet.name == name && snippet.prefix == prefix)
        {
            return Err(format!("{name} ({prefix}): missing classified snippet."));
        }
    }
    Ok(groups)
}

// Use the same create-new, unique temporary-file approach as the existing
// CLI diagnostics tests. No editor, network access or program execution.
static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

struct ScriptFile(PathBuf);

impl ScriptFile {
    fn new(source: &str) -> Self {
        for _ in 0..100 {
            let serial = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "vilok-editor-snippet-{}-{serial}.vilok",
                std::process::id()
            ));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let script = Self(path);
                    file.write_all(source.as_bytes()).unwrap();
                    return script;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => panic!("could not create test script: {error}"),
            }
        }
        panic!("could not choose a unique test script name");
    }
}

impl Drop for ScriptFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn check_source(source: &str) -> Output {
    let script = ScriptFile::new(source);
    Command::new(env!("CARGO_BIN_EXE_vilok"))
        .arg("check")
        .arg(&script.0)
        .stdin(Stdio::null())
        .output()
        .expect("could not run ViLok checker")
}

fn checker_passed(output: &Output) -> bool {
    output.status.success()
        && String::from_utf8_lossy(&output.stdout).trim() == "Check passed. No steps ran."
        && output.stderr.is_empty()
}

fn report(group: &str, snippet: &Snippet, output: &Output) {
    println!(
        "{group} {} ({}, {}): {}{}",
        snippet.name,
        snippet.prefix,
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}

#[test]
fn catalog_snippets_are_checked_in_separate_approval_groups() {
    let groups = prepare_catalog(CATALOG, APPROVED, CANDIDATES).unwrap();
    let mut failures = Vec::new();
    for snippet in &groups.approved {
        let output = check_source(&snippet.source);
        report("Approved", snippet, &output);
        if !checker_passed(&output) {
            failures.push(format!("{}:\n{}", snippet.prefix, snippet.source));
        }
    }
    println!(
        "Approved snippets: {}/{} passed.",
        groups.approved.len() - failures.len(),
        groups.approved.len()
    );

    // Candidate results are deliberately informational, not counted toward
    // the approved gate. Still parse, expand and check every candidate.
    let mut candidate_passes = 0;
    for snippet in &groups.candidates {
        let output = check_source(&snippet.source);
        report("Candidate", snippet, &output);
        if checker_passed(&output) {
            candidate_passes += 1;
        } else {
            // An ordinary checker rejection is an informational candidate
            // result, but a crash or unexpected output must still fail.
            assert!(
                output.status.code() == Some(1)
                    && output.stdout.is_empty()
                    && String::from_utf8_lossy(&output.stderr).contains("No steps ran."),
                "Unexpected checker outcome for candidate {}",
                snippet.prefix
            );
        }
    }
    if groups.candidates.is_empty() {
        println!("Candidate snippets: none in the catalog.");
    } else {
        println!(
            "Candidate snippets: {}/{} checker passes (not approved).",
            candidate_passes,
            groups.candidates.len()
        );
    }
    assert!(
        failures.is_empty(),
        "Approved snippet check failed:\n{}",
        failures.join("\n")
    );
}

#[test]
fn mirrored_tab_stops_and_final_stops_expand_deterministically() {
    assert_eq!(
        expand("show $1\nset ${1:count} to 3\nshow ${1}\n$0").unwrap(),
        "show count\nset count to 3\nshow count\n"
    );
    assert_eq!(
        expand("repeat ${1:3} times\n\t${0:show \"Hello!\"}\nend repeat").unwrap(),
        "repeat 3 times\n\tshow \"Hello!\"\nend repeat"
    );
    assert_eq!(
        expand("set ${1:price} to ${1:price} + ${2:5}").unwrap(),
        "set price to price + 5"
    );
}

#[test]
fn malformed_or_inconsistent_tab_stops_fail() {
    for invalid in [
        "${1",
        "${1|one,two|}",
        "${TM_FILENAME}",
        "${1:${2:nested}}",
        "\\$1",
        "show $1",
        "${1:price} ${1:cost}",
        "${4294967296:x}",
    ] {
        assert!(expand(invalid).is_err(), "{invalid:?}");
    }
    let oversized = format!("${{1:{}}}{}", "x".repeat(4096), "$1".repeat(256));
    assert!(
        expand(&oversized)
            .unwrap_err()
            .contains("source byte limit")
    );
}

#[test]
fn malformed_unclassified_or_missing_entries_fail() {
    let expected = &[("Hello", "hello", "")];
    for invalid in [
        "{",
        r#"{"Hello":{"prefix":"hello","body":[1]}}"#,
        r#"{"Hello":{"prefix":"hello","body":[]}}"#,
        r#"{"New":{"prefix":"new","body":["show 1"]}}"#,
        r#"{"Hello":{"prefix":"other","body":["show 1"]}}"#,
        r#"{"Hello":{"prefix":"hello","body":["show 1"]},"Hello":{"prefix":"hello","body":["show 2"]}}"#,
    ] {
        assert!(
            prepare_catalog(invalid, expected, &[]).is_err(),
            "{invalid:?}"
        );
    }
    assert!(
        prepare_catalog(
            r#"{"Hello":{"prefix":"hello","body":["show 1"]}}"#,
            &[("Hello", "hello", ""), ("Other", "other", "")],
            &[],
        )
        .unwrap_err()
        .contains("missing classified snippet")
    );
    assert!(
        prepare_catalog(
            r#"{"Hello":{"prefix":"hello","body":["show 1"]},"Other":{"prefix":"hello","body":["show 2"]}}"#,
            &[("Hello", "hello", ""), ("Other", "hello", "")],
            &[],
        )
        .unwrap_err()
        .contains("duplicate prefix")
    );
    assert!(
        prepare_catalog(
            r#"{"Hello":{"prefix":"hello","body":["show 1"]}}"#,
            expected,
            expected,
        )
        .unwrap_err()
        .contains("conflicting classifications")
    );
}

#[test]
fn candidate_classification_is_separate_even_if_checker_rejects_it() {
    let fixture = r#"{
        "Approved":{"prefix":"ok","body":"show 1"},
        "Candidate":{"prefix":"candidate","body":["show missing"]}
    }"#;
    let groups = prepare_catalog(
        fixture,
        &[("Approved", "ok", "")],
        &[("Candidate", "candidate", "")],
    )
    .unwrap();
    assert_eq!(groups.approved.len(), 1);
    assert_eq!(groups.candidates.len(), 1);
    assert!(checker_passed(&check_source(&groups.approved[0].source)));
    let output = check_source(&groups.candidates[0].source);
    report("Synthetic candidate", &groups.candidates[0], &output);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
}

#[test]
fn checker_negative_control_rejects_an_expansion_without_its_required_context() {
    let source = expand("set ${1:price} to ${1:price} + 5").unwrap();
    let output = check_source(&source);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    println!("Negative control: {stderr}");
    assert!(stderr.contains("Line 1:") && stderr.contains("No steps ran."));
}

#[test]
fn duplicate_approved_classifications_fail() {
    let fixture = r#"{"Hello":{"prefix":"hello","body":"show 1"}}"#;
    let duplicate = &[("Hello", "hello", ""), ("Hello", "hello", "")];
    assert!(
        prepare_catalog(fixture, duplicate, &[])
            .unwrap_err()
            .contains("duplicate approved classification")
    );
}

#[test]
fn duplicate_candidate_classifications_fail() {
    let fixture = r#"{"Hello":{"prefix":"hello","body":"show 1"}}"#;
    let duplicate = &[
        ("Hello", "hello", ""),
        ("Hello", "hello", "set value to 1\n"),
    ];
    assert!(
        prepare_catalog(fixture, &[], duplicate)
            .unwrap_err()
            .contains("duplicate candidate classification")
    );
}
