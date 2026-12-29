#![forbid(unsafe_code)]
//! Deterministic, dependency-free adversarial testing for the shared engine.
//!
//! Untrusted source and untrusted answers must never crash the checker or the
//! runner, never escape a host budget, and always behave the same way twice.
//! Every case here is generated from a fixed seed, so a failure can be replayed
//! exactly. See `docs/fuzzing.md` for the invariants and the long-run knobs.

use std::io::Cursor;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Once;
use std::{env, fs, thread};

use vilok::budget::{self, Budgets};
use vilok::engine;
use vilok::web::play::{self, PLAYGROUND_OUTPUT_LIMIT, PLAYGROUND_OUTPUT_LIMIT_MESSAGE};

/// Name of the threads that run single cases; their panics are expected.
const CASE_THREAD: &str = "vilok-fuzz-case";

/// The default stack of a `wasm32-unknown-unknown` program, which is where the
/// browser worker runs the engine. Release builds must fit inside it.
const WASM_DEFAULT_STACK: usize = 1024 * 1024;
/// Unoptimized frames are several times larger; keep a generous margin so the
/// debug test matrix (Windows, macOS, Linux) checks crashes, not frame sizes.
const DEBUG_STACK: usize = 4 * 1024 * 1024;

fn case_stack() -> usize {
    if let Ok(value) = env::var("VILOK_FUZZ_STACK") {
        return value
            .trim()
            .parse()
            .expect("VILOK_FUZZ_STACK must be bytes");
    }
    if cfg!(debug_assertions) {
        DEBUG_STACK
    } else {
        WASM_DEFAULT_STACK
    }
}

/// Fixed answer lines shared by every generated run. They cover numbers,
/// text, a blank line, a negative number and a decimal.
const ANSWERS: &[u8] = b"5\nabc\n3\n\n-2\nyes\n2.5\n0\n";

fn tight_budgets() -> Budgets {
    Budgets {
        source_bytes: 256 * 1024,
        answer_bytes: 256,
        total_input_bytes: 4 * 1024,
        output_bytes: 32 * 1024,
        value_bytes: 16 * 1024,
    }
}

// ---------------------------------------------------------------------------
// Seeds, repeatable randomness and configuration
// ---------------------------------------------------------------------------

/// SplitMix64: tiny, well distributed and identical on every platform.
struct Rng(u64);

impl Rng {
    fn new(seed: u64, stream: u64) -> Self {
        Self(seed ^ stream.wrapping_mul(0xA076_1D64_78BD_642F))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        assert!(n > 0);
        (self.next() % n as u64) as usize
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

fn env_number(name: &str, default: u64) -> u64 {
    match env::var(name) {
        Ok(value) => value
            .trim()
            .parse()
            .unwrap_or_else(|_| panic!("{name} must be a whole number, got {value:?}")),
        Err(_) => default,
    }
}

/// Seed for every strategy. Change it with `VILOK_FUZZ_SEED` to explore.
fn seed() -> u64 {
    env_number("VILOK_FUZZ_SEED", 0x5EED_F1A5)
}

/// Cases per strategy. The default keeps the three-platform CI fast; raise it
/// with `VILOK_FUZZ_CASES` for a long local run.
fn cases(default: u64) -> usize {
    env_number("VILOK_FUZZ_CASES", default) as usize
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn vilok_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            vilok_files(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "vilok") {
            found.push(path);
        }
    }
}

/// Every tracked example and design preview program, in a stable order.
fn seed_corpus() -> Vec<String> {
    let mut paths = Vec::new();
    for dir in ["examples", "docs/design", "tests/fuzz-corpus"] {
        vilok_files(&root().join(dir), &mut paths);
    }
    paths.sort();
    let corpus: Vec<String> = paths
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect();
    assert!(
        corpus.len() >= 10,
        "the seed corpus should include the examples"
    );
    corpus
}

fn vocabulary(corpus: &[String]) -> Vec<String> {
    let mut words: Vec<String> = corpus
        .iter()
        .flat_map(|source| source.split_whitespace().map(str::to_owned))
        .collect();
    words.sort();
    words.dedup();
    words
}

// ---------------------------------------------------------------------------
// Running one case under a panic guard and a fixed stack
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    /// The checker refused the program. No step may have run.
    Rejected(String),
    /// The program ran; the result and every output byte are recorded.
    Ran {
        result: Result<(), String>,
        output: Vec<u8>,
    },
}

/// Checks and runs one case on a fresh thread with a fixed stack, turning any
/// panic into an error instead of aborting the whole suite.
fn execute(source: &str, answers: &[u8], budgets: &Budgets) -> Result<Outcome, String> {
    let source = source.to_owned();
    let answers = answers.to_vec();
    let budgets = budgets.clone();
    let worker = thread::Builder::new()
        .name(CASE_THREAD.into())
        .stack_size(case_stack())
        .spawn(move || {
            panic::catch_unwind(AssertUnwindSafe(|| {
                match engine::check_with_budgets(&source, &budgets) {
                    Err(message) => Outcome::Rejected(message),
                    Ok(program) => {
                        let mut input = Cursor::new(answers);
                        let mut output = Vec::new();
                        let result = program.run_with_budgets(&mut input, &mut output, &budgets);
                        Outcome::Ran { result, output }
                    }
                }
            }))
        })
        .expect("spawn a fuzz case thread");
    match worker.join() {
        Ok(Ok(outcome)) => Ok(outcome),
        Ok(Err(payload)) | Err(payload) => Err(panic_text(payload.as_ref())),
    }
}

fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_owned()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "a panic without a message".into()
    }
}

/// Keeps panic messages from flooding the log while a case is caught. The
/// invariant failure printed afterwards names the seed, case and reproducer.
///
/// Tests run in parallel, so the hook is installed once for the whole test
/// binary and never swapped back: it hides only panics on fuzz-case threads and
/// passes every other panic to the hook that was there before.
fn quiet_panics<T>(body: impl FnOnce() -> T) -> T {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            if thread::current().name() != Some(CASE_THREAD) {
                previous(info);
            }
        }));
    });
    body()
}

/// Saves a failing case to the temporary folder and stops the test with
/// everything needed to replay it.
fn report(strategy: &str, case: usize, source: &str, answers: &[u8], problem: &str) -> ! {
    let dir = env::temp_dir();
    let stem = format!("vilok-fuzz-{strategy}-{}-{case}", seed());
    let source_path = dir.join(format!("{stem}.vilok"));
    let answers_path = dir.join(format!("{stem}.answers"));
    let _ = fs::write(&source_path, source);
    let _ = fs::write(&answers_path, answers);
    panic!(
        "{strategy} case {case} with VILOK_FUZZ_SEED={} broke an invariant: {problem}\n\
         reproducer: {}\nanswers: {}",
        seed(),
        source_path.display(),
        answers_path.display()
    );
}

/// The invariants every untrusted program must meet.
///
/// 1. Checking and running never panic or overflow the fixed stack.
/// 2. Output never exceeds the host output budget.
/// 3. The same source and answers give the same result and bytes twice.
/// 4. With a smaller output budget, output is a prefix of the full output and
///    the run stops with an error instead of reporting success.
/// 5. Error messages never repeat a raw answer longer than the answer budget.
fn assert_invariants(strategy: &str, case: usize, source: &str, answers: &[u8], budgets: &Budgets) {
    let first = execute(source, answers, budgets).unwrap_or_else(|panic| {
        report(strategy, case, source, answers, &format!("panic: {panic}"))
    });
    let second = execute(source, answers, budgets).unwrap_or_else(|panic| {
        report(strategy, case, source, answers, &format!("panic: {panic}"))
    });
    if first != second {
        report(
            strategy,
            case,
            source,
            answers,
            "two runs gave different results",
        );
    }
    let Outcome::Ran { result, output } = first else {
        return;
    };
    if output.len() > budgets.output_bytes {
        report(
            strategy,
            case,
            source,
            answers,
            "output exceeded its budget",
        );
    }
    if let Err(message) = &result
        && message.len() > budgets.answer_bytes + 4096
    {
        report(
            strategy,
            case,
            source,
            answers,
            "error message grew without bound",
        );
    }
    if output.len() >= 2 {
        let smaller = Budgets {
            output_bytes: output.len() / 2,
            ..budgets.clone()
        };
        match execute(source, answers, &smaller) {
            Err(panic) => report(strategy, case, source, answers, &format!("panic: {panic}")),
            Ok(Outcome::Rejected(_)) => report(
                strategy,
                case,
                source,
                answers,
                "an output budget changed whether the program checks",
            ),
            Ok(Outcome::Ran {
                result: cut_result,
                output: cut,
            }) => {
                if cut.len() > smaller.output_bytes || !output.starts_with(&cut) {
                    report(
                        strategy,
                        case,
                        source,
                        answers,
                        "a smaller output budget did not give a prefix of the full output",
                    );
                }
                if cut_result.is_ok() {
                    report(
                        strategy,
                        case,
                        source,
                        answers,
                        "a run that hit its output budget reported success",
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Strategy 1: mutate real programs line by line and word by word
// ---------------------------------------------------------------------------

const HOSTILE_WORDS: &[&str] = &[
    "0",
    "-1",
    "-0",
    "1000000",
    "99999999999999999999999999999999999999",
    "0.000000001",
    "2.5",
    "1,000",
    "2.5e3",
    "\"\"",
    "\"é\"",
    "\"\u{202e}txt\"",
    "\"\u{0}\"",
    "(",
    ")",
    "((",
    "\"",
    "note",
    "end",
    "otherwise",
    "give back",
    "using",
    "with",
    "and",
    "or",
    "list of",
    "item 0 of",
    "\t",
    "\r",
];

fn mutate(rng: &mut Rng, corpus: &[String], words: &[String]) -> String {
    let base = rng.pick(corpus);
    let mut lines: Vec<String> = base.lines().map(str::to_owned).collect();
    for _ in 0..1 + rng.below(6) {
        if lines.is_empty() {
            lines.push(String::new());
        }
        let at = rng.below(lines.len());
        match rng.below(10) {
            0 => {
                lines.remove(at);
            }
            1 => {
                let line = lines[at].clone();
                lines.insert(at, line);
            }
            2 => {
                let other = rng.below(lines.len());
                lines.swap(at, other);
            }
            3 => {
                let donor: Vec<&str> = rng.pick(corpus).lines().collect();
                if !donor.is_empty() {
                    lines.insert(at, rng.pick(&donor).to_string());
                }
            }
            4 => {
                let mut parts: Vec<String> = lines[at].split(' ').map(str::to_owned).collect();
                let place = rng.below(parts.len() + 1);
                parts.insert(place, rng.pick(words).clone());
                lines[at] = parts.join(" ");
            }
            5 => {
                let mut parts: Vec<String> = lines[at].split(' ').map(str::to_owned).collect();
                parts.remove(rng.below(parts.len()));
                lines[at] = parts.join(" ");
            }
            6 => {
                let line = &lines[at];
                let mut cut = rng.below(line.len() + 1);
                while !line.is_char_boundary(cut) {
                    cut -= 1;
                }
                lines[at] = line[..cut].to_owned();
            }
            7 => {
                let mut parts: Vec<String> = lines[at].split(' ').map(str::to_owned).collect();
                let place = rng.below(parts.len());
                parts[place] = rng.pick(HOSTILE_WORDS).to_string();
                lines[at] = parts.join(" ");
            }
            8 => {
                let start = rng.below(lines.len());
                let end = (start + 1 + rng.below(20)).min(lines.len());
                let chunk = lines[start..end].to_vec();
                for (offset, line) in chunk.into_iter().enumerate() {
                    lines.insert(at + offset, line);
                }
            }
            _ => {
                let indent = " ".repeat(rng.below(3) * 4);
                lines[at] = format!("{indent}{}", lines[at].trim_start());
            }
        }
    }
    let ending = if rng.below(4) == 0 { "\r\n" } else { "\n" };
    lines.join(ending)
}

#[test]
fn mutated_programs_never_crash_or_escape_budgets() {
    let corpus = seed_corpus();
    let words = vocabulary(&corpus);
    let budgets = tight_budgets();
    let mut rng = Rng::new(seed(), 1);
    quiet_panics(|| {
        for case in 0..cases(800) {
            let source = mutate(&mut rng, &corpus, &words);
            assert_invariants("mutated", case, &source, ANSWERS, &budgets);
        }
    });
}

// ---------------------------------------------------------------------------
// Strategy 2: generate well-formed programs that reach the runner
// ---------------------------------------------------------------------------

const TASK_CHAIN: usize = 20;

fn chain_name(index: usize) -> String {
    format!("chain_{}", (b'a' + index as u8) as char)
}

fn number(rng: &mut Rng, depth: usize) -> String {
    if depth == 0 || rng.below(3) == 0 {
        return match rng.below(7) {
            0 => "a".into(),
            1 => "b".into(),
            2 => "c".into(),
            3 => "length of nums".into(),
            4 => "length of words".into(),
            5 => format!("{}", rng.below(2_000) as i64 - 50),
            _ => rng.pick(&["0", "-1", "2.5", "1000000000000"]).to_string(),
        };
    }
    match rng.below(7) {
        0 => format!("{} + {}", number(rng, depth - 1), number(rng, 0)),
        1 => format!("({}) * {}", number(rng, depth - 1), number(rng, 0)),
        2 => format!("{} - ({})", number(rng, 0), number(rng, depth - 1)),
        3 => format!(
            "round ({} / {}) to 2 places",
            number(rng, 0),
            number(rng, 0)
        ),
        4 => format!("item {} of nums", number(rng, 0)),
        5 => format!("{} * {}", number(rng, 0), number(rng, 0)),
        _ => format!("({})", number(rng, depth - 1)),
    }
}

fn condition(rng: &mut Rng) -> String {
    let compare = rng.pick(&[
        "is",
        "is at least",
        "is at most",
        "is more than",
        "is less than",
    ]);
    let first = format!("{} {compare} {}", number(rng, 1), number(rng, 0));
    match rng.below(4) {
        0 => format!("{first} and {}", condition(rng)),
        1 => format!("{first} or {} is {}", number(rng, 0), number(rng, 0)),
        _ => first,
    }
}

fn block(rng: &mut Rng, depth: usize, indent: usize, out: &mut Vec<String>) {
    let pad = " ".repeat(indent * 4);
    for _ in 0..1 + rng.below(4) {
        let choice = if depth == 0 {
            rng.below(9)
        } else {
            rng.below(16)
        };
        match choice {
            0 => out.push(format!("{pad}set a to {}", number(rng, 2))),
            1 => out.push(format!("{pad}set b to {}", number(rng, 2))),
            2 => out.push(format!("{pad}show {}", number(rng, 2))),
            3 => out.push(format!(
                "{pad}set label to label with {}",
                rng.pick(&["\"x\"", "\"é\"", "label", "\"\"", "a"])
            )),
            4 => out.push(format!("{pad}add {} to nums", number(rng, 1))),
            5 => out.push(format!("{pad}show label with length of nums")),
            6 => out.push(format!("{pad}ask for a number as c")),
            7 => out.push(format!("{pad}ask for text as reply")),
            8 => out.push(format!("{pad}set b to twice using {}", number(rng, 0))),
            9 | 10 => {
                out.push(format!("{pad}if {}", condition(rng)));
                block(rng, depth - 1, indent + 1, out);
                if rng.below(2) == 0 {
                    out.push(format!("{pad}otherwise"));
                    block(rng, depth - 1, indent + 1, out);
                }
                out.push(format!("{pad}end if"));
            }
            11 => {
                out.push(format!("{pad}repeat {} times", number(rng, 1)));
                block(rng, depth - 1, indent + 1, out);
                out.push(format!("{pad}end repeat"));
            }
            12 => {
                let item = format!("item_{}", (b'a' + indent as u8) as char);
                out.push(format!("{pad}for each {item} in nums"));
                out.push(format!("{pad}    set a to a + {item}"));
                block(rng, depth - 1, indent + 1, out);
                out.push(format!("{pad}end for"));
            }
            13 => {
                out.push(format!("{pad}try"));
                block(rng, depth - 1, indent + 1, out);
                out.push(format!("{pad}otherwise"));
                block(rng, depth - 1, indent + 1, out);
                out.push(format!("{pad}end try"));
            }
            14 => {
                out.push(format!("{pad}repeat while {}", condition(rng)));
                out.push(format!("{pad}    set a to a + 1"));
                block(rng, depth - 1, indent + 1, out);
                out.push(format!("{pad}end repeat"));
            }
            _ => out.push(format!(
                "{pad}set a to {} using {}",
                chain_name(rng.below(TASK_CHAIN)),
                number(rng, 0)
            )),
        }
    }
}

fn generate(rng: &mut Rng) -> String {
    let mut out = vec![
        "set a to 1".to_owned(),
        "set b to 2".into(),
        "set c to 3".into(),
        "set reply to \"\"".into(),
        "set label to \"start\"".into(),
        "set nums to list of 1, 2, 3, 4".into(),
        "set words to list of \"a\", \"b\"".into(),
    ];
    let depth = 1 + rng.below(4);
    block(rng, depth, 0, &mut out);
    out.extend(
        [
            "task twice using v as number",
            "    give back v * 2",
            "end task",
        ]
        .map(str::to_owned),
    );
    // A chain longer than the call-depth limit, so deep calls are exercised.
    for index in 0..TASK_CHAIN {
        out.push(format!("task {} using v as number", chain_name(index)));
        if index + 1 < TASK_CHAIN {
            out.push(format!("    set rest to {} using v", chain_name(index + 1)));
            out.push("    give back rest + 1".into());
        } else {
            out.push("    give back v".into());
        }
        out.push("end task".into());
    }
    out.join("\n")
}

#[test]
fn generated_programs_never_crash_or_escape_budgets() {
    let words = vocabulary(&seed_corpus());
    let budgets = tight_budgets();
    let mut rng = Rng::new(seed(), 2);
    let mut reached_runner = 0;
    quiet_panics(|| {
        for case in 0..cases(250) {
            let mut source = generate(&mut rng);
            // Half the cases are nudged off the grammar to probe error paths.
            if rng.below(2) == 0 {
                let generated = [source];
                source = mutate(&mut rng, &generated, &words);
            }
            if matches!(execute(&source, ANSWERS, &budgets), Ok(Outcome::Ran { .. })) {
                reached_runner += 1;
            }
            assert_invariants("generated", case, &source, ANSWERS, &budgets);
        }
    });
    assert!(
        reached_runner > 0,
        "the generator should produce programs that pass the checker"
    );
}

// ---------------------------------------------------------------------------
// Strategy 3: hostile answer streams against programs that ask questions
// ---------------------------------------------------------------------------

const ASKING_PROGRAMS: &[&str] = &[
    "ask for a number as n\nshow n * 2\n",
    "ask for text as name\nshow \"Hi\" with name\nshow length of name\n",
    "set total to 0\nrepeat 40 times\n    ask for a number as n\n    set total to total + n\nend repeat\nshow total\n",
    "set seen to list of \"x\"\nrepeat 30 times\n    ask for text as t\n    add t to seen\n    set joined to t with t with t\nend repeat\nshow length of seen\n",
    "try\n    ask for a number as n\n    show 100 / n\notherwise\n    show \"no\"\nend try\n",
];

fn hostile_answers(rng: &mut Rng, budgets: &Budgets) -> Vec<u8> {
    let mut bytes = Vec::new();
    while bytes.len() < budgets.total_input_bytes + 512 {
        match rng.below(10) {
            0 => bytes.extend(std::iter::repeat_n(
                b'9',
                budgets.answer_bytes + rng.below(3),
            )),
            1 => bytes.extend_from_slice(&[0xff, 0xfe, b'\n']),
            2 => bytes.extend_from_slice(&[0xc3]), // a split two-byte character
            3 => bytes.extend_from_slice(b"\r\n"),
            4 => bytes.push(b'\r'),
            5 => bytes.extend_from_slice("é\u{202e}\n".as_bytes()),
            6 => bytes.extend_from_slice(b"1e9\n-0\n2,5\n"),
            7 => bytes.extend_from_slice(b"\n\n\n"),
            8 => {
                let length = rng.below(64);
                bytes.extend((0..length).map(|_| rng.below(256) as u8));
            }
            _ => bytes.extend_from_slice(format!("{}\n", rng.below(1000)).as_bytes()),
        }
        if rng.below(12) == 0 {
            break;
        }
    }
    bytes
}

#[test]
fn hostile_answer_streams_never_crash_or_escape_budgets() {
    let budgets = tight_budgets();
    let mut rng = Rng::new(seed(), 3);
    quiet_panics(|| {
        for case in 0..cases(300) {
            let program = rng.pick(ASKING_PROGRAMS);
            let answers = hostile_answers(&mut rng, &budgets);
            assert_invariants("answers", case, program, &answers, &budgets);
        }
    });
}

// ---------------------------------------------------------------------------
// Strategy 4: raw bytes through the bounded source reader and checker
// ---------------------------------------------------------------------------

#[test]
fn raw_source_bytes_never_crash_the_reader_or_checker() {
    let budgets = Budgets {
        source_bytes: 2048,
        ..tight_budgets()
    };
    let corpus = seed_corpus();
    let mut rng = Rng::new(seed(), 4);
    quiet_panics(|| {
        for case in 0..cases(600) {
            let mut bytes: Vec<u8> = rng.pick(&corpus).as_bytes().to_vec();
            bytes.truncate(rng.below(budgets.source_bytes + 64));
            for _ in 0..rng.below(8) {
                if bytes.is_empty() {
                    break;
                }
                let at = rng.below(bytes.len());
                bytes[at] = rng.below(256) as u8;
            }
            if rng.below(5) == 0 {
                bytes.splice(0..0, [0xef, 0xbb, 0xbf]);
            }
            let read = budget::read_source(Cursor::new(bytes.clone()), &budgets);
            match read {
                Ok(text) => {
                    if text.len() > budgets.source_bytes {
                        report(
                            "raw",
                            case,
                            &text,
                            b"",
                            "reader returned more than the budget",
                        );
                    }
                    assert_invariants("raw", case, &text, ANSWERS, &budgets);
                }
                Err(_) => {
                    let fits = bytes.len() <= budgets.source_bytes;
                    let valid = std::str::from_utf8(&bytes).is_ok();
                    if fits && valid {
                        report(
                            "raw",
                            case,
                            &String::from_utf8_lossy(&bytes),
                            b"",
                            "reader refused valid text inside the budget",
                        );
                    }
                }
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Strategy 5: the browser runner must agree with the terminal runner
// ---------------------------------------------------------------------------

/// Runs one source through the browser runner and through the native runner
/// with the same default budgets, on the fixed stack and under a panic guard.
fn compare_hosts(source: &str, answers: &str) -> Result<Option<String>, String> {
    let source = source.to_owned();
    let answers = answers.to_owned();
    let worker = thread::Builder::new()
        .name(CASE_THREAD.into())
        .stack_size(case_stack())
        .spawn(move || {
            panic::catch_unwind(AssertUnwindSafe(|| {
                let browser = play::run(&source, &answers, PLAYGROUND_OUTPUT_LIMIT);
                let budgets = Budgets::default();
                let (native_ok, native_output, native_message) =
                    match engine::check_with_budgets(&source, &budgets) {
                        Err(message) => (false, Vec::new(), message),
                        Ok(program) => {
                            let mut input = Cursor::new(answers.as_bytes().to_vec());
                            let mut output = Vec::new();
                            match program.run_with_budgets(&mut input, &mut output, &budgets) {
                                Ok(()) => (true, output, String::new()),
                                Err(message) => (false, output, message),
                            }
                        }
                    };
                if native_output.len() > PLAYGROUND_OUTPUT_LIMIT {
                    if browser.ok
                        || browser.message != PLAYGROUND_OUTPUT_LIMIT_MESSAGE
                        || !native_output.starts_with(&browser.output)
                        || browser.output.len() != PLAYGROUND_OUTPUT_LIMIT
                    {
                        return Some("the browser did not stop at its output cap".to_owned());
                    }
                    return None;
                }
                if browser.ok != native_ok {
                    return Some(format!(
                        "browser ok={} but terminal ok={native_ok}",
                        browser.ok
                    ));
                }
                if browser.output != native_output {
                    return Some("browser and terminal output differ".to_owned());
                }
                if browser.message != native_message {
                    return Some(format!(
                        "browser said {:?} but terminal said {native_message:?}",
                        browser.message
                    ));
                }
                None
            }))
        })
        .expect("spawn a fuzz case thread");
    match worker.join() {
        Ok(Ok(problem)) => Ok(problem),
        Ok(Err(payload)) | Err(payload) => Err(panic_text(payload.as_ref())),
    }
}

#[test]
fn browser_and_terminal_runners_agree() {
    let corpus = seed_corpus();
    let words = vocabulary(&corpus);
    let answers = std::str::from_utf8(ANSWERS).unwrap();
    let mut rng = Rng::new(seed(), 5);
    quiet_panics(|| {
        for case in 0..cases(200) {
            let source = if rng.below(2) == 0 {
                generate(&mut rng)
            } else {
                mutate(&mut rng, &corpus, &words)
            };
            match compare_hosts(&source, answers) {
                Ok(None) => {}
                Ok(Some(problem)) => report("hosts", case, &source, ANSWERS, &problem),
                Err(panic) => report("hosts", case, &source, ANSWERS, &format!("panic: {panic}")),
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Stack headroom at the deepest nesting the limits allow
// ---------------------------------------------------------------------------

/// The parser allows 32 nested blocks and 32 nested brackets, and the runner
/// allows 16 nested task calls. This builds a chain of `tasks` tasks whose
/// bodies each nest `blocks` `if` blocks and 32 levels of brackets.
fn deepest_program(tasks: usize, blocks: usize) -> String {
    let mut out = vec![
        "set start to 1".to_owned(),
        format!("set result to {} using start", chain_name(0)),
        "show result".into(),
    ];
    let brackets = |inner: &str| format!("{}{inner}{}", "(".repeat(32), " + 0)".repeat(32));
    for index in 0..tasks {
        out.push(format!("task {} using v as number", chain_name(index)));
        for level in 0..blocks {
            out.push(format!(
                "{}if v is at least {}",
                " ".repeat((level + 1) * 4),
                brackets("0")
            ));
        }
        let pad = " ".repeat((blocks + 1) * 4);
        if index + 1 < tasks {
            out.push(format!(
                "{pad}set rest to {} using {}",
                chain_name(index + 1),
                brackets("v")
            ));
            out.push(format!("{pad}give back rest"));
        } else {
            out.push(format!("{pad}give back {}", brackets("v + 1")));
        }
        for level in (0..blocks).rev() {
            out.push(format!("{}end if", " ".repeat((level + 1) * 4)));
        }
        out.push("    give back 0".into());
        out.push("end task".into());
    }
    out.join("\n")
}

#[test]
fn deepest_allowed_nesting_fits_the_wasm_stack() {
    let budgets = Budgets::default();
    // 16 tasks deep, each nesting 32 blocks inside its body.
    let deepest = deepest_program(16, 32);
    match execute(&deepest, b"", &budgets) {
        Ok(Outcome::Ran {
            result: Ok(()),
            output,
        }) => assert_eq!(String::from_utf8(output).unwrap(), "2\n"),
        other => panic!("the deepest allowed program should run: {other:?}"),
    }

    // One more task call stops cleanly at the call-depth limit.
    match execute(&deepest_program(17, 32), b"", &budgets) {
        Ok(Outcome::Ran {
            result: Err(message),
            output,
        }) => {
            assert!(message.contains("call-depth limit"), "{message}");
            assert!(output.is_empty());
        }
        other => panic!("one call too deep should stop cleanly: {other:?}"),
    }

    // One more block level is refused by the checker before anything runs.
    match execute(&deepest_program(2, 33), b"", &budgets) {
        Ok(Outcome::Rejected(message)) => assert!(message.contains("32 levels"), "{message}"),
        other => panic!("33 nested blocks should be refused: {other:?}"),
    }

    // Very deep brackets are refused, not recursed into.
    let brackets = format!("set a to {}1{}\nshow a", "(".repeat(5000), ")".repeat(5000));
    match execute(&brackets, b"", &budgets) {
        Ok(Outcome::Rejected(message)) => assert!(message.contains("32 levels"), "{message}"),
        other => panic!("5000 nested brackets should be refused: {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Replayed regression corpus
// ---------------------------------------------------------------------------

/// Each file in `tests/fuzz-corpus` is a past finding or a boundary case. A
/// first line `note expect check error: TEXT` or `note expect output: TEXT`
/// pins the exact behavior; every file also meets the general invariants.
#[test]
fn regression_corpus_replays() {
    let mut paths = Vec::new();
    vilok_files(&root().join("tests/fuzz-corpus"), &mut paths);
    paths.sort();
    assert!(
        !paths.is_empty(),
        "the regression corpus should not be empty"
    );
    let budgets = tight_budgets();
    quiet_panics(|| {
        for (case, path) in paths.iter().enumerate() {
            let source = fs::read_to_string(path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            assert_invariants("corpus", case, &source, ANSWERS, &budgets);
            let expectation = source.lines().next().unwrap_or_default();
            let outcome = execute(&source, ANSWERS, &budgets).unwrap();
            if let Some(expected) = expectation.strip_prefix("note expect check error: ") {
                match outcome {
                    Outcome::Rejected(message) => {
                        assert!(message.contains(expected), "{name}: {message}")
                    }
                    other => panic!("{name} should be refused by the checker: {other:?}"),
                }
            } else if let Some(expected) = expectation.strip_prefix("note expect output: ") {
                match outcome {
                    Outcome::Ran {
                        result: Ok(()),
                        output,
                    } => assert_eq!(
                        String::from_utf8(output).unwrap().trim_end(),
                        expected.replace("\\n", "\n"),
                        "{name}"
                    ),
                    other => panic!("{name} should run: {other:?}"),
                }
            } else {
                panic!("{name} must start with a `note expect ...` line");
            }
        }
    });
}

// ---------------------------------------------------------------------------
// Diagnostics must not depend on hash order
// ---------------------------------------------------------------------------

/// Found by the generated strategy: the recursive-call check walked a hash
/// set, so the same program named a different cycle from run to run. Every
/// fresh check below gets new hash seeds, so this repeats it many times.
#[test]
fn recursive_task_cycle_is_reported_in_source_order() {
    let source = "set result to loop_c using 1\nshow result\n\
                  task loop_e using v as number\n    set next to loop_c using v\n    give back next\nend task\n\
                  task loop_c using v as number\n    set next to loop_d using v\n    give back next\nend task\n\
                  task loop_d using v as number\n    set next to loop_e using v\n    give back next\nend task\n";
    let expected = "Recursive task calls are not supported: \
                    'loop_e' -> 'loop_c' -> 'loop_d' -> 'loop_e'.";
    for _ in 0..64 {
        let Err(message) = engine::check(source) else {
            panic!("a recursive task cycle must be refused");
        };
        assert!(message.contains(expected), "{message}");
    }
}
