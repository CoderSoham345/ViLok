use crate::dom::window;
use crate::dom::*;
use crate::ingress;
use std::{cell::RefCell, collections::BTreeSet};
use vilok::web::{
    content::{self, Example, Lesson},
    find, highlight,
};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::*;

const THEME: &str = "vilok-pg-theme";
const FONT: &str = "vilok-pg-font-size";
const AUTOSAVE: &str = "vilok-pg-autosave";
const DRAFT: &str = "vilok-pg-draft";
const PROGRESS: &str = "vilok-pg-progress";

#[derive(Clone, Copy)]
enum Program {
    Example(&'static Example),
    Lesson(&'static Lesson),
}
impl Program {
    fn code(self) -> &'static str {
        match self {
            Self::Example(e) => e.code,
            Self::Lesson(l) => l.code,
        }
    }
    fn input(self) -> &'static str {
        match self {
            Self::Example(e) => e.default_input,
            Self::Lesson(l) => l.default_input,
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Example(e) => e.title,
            Self::Lesson(l) => l.title,
        }
    }
    fn id(self) -> String {
        match self {
            Self::Example(e) => e.id.into(),
            Self::Lesson(l) => format!("lesson-{}", l.id),
        }
    }
}

struct WorkerHandle {
    worker: Worker,
    _message: Closure<dyn FnMut(MessageEvent)>,
    _error: Closure<dyn FnMut(ErrorEvent)>,
}
impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.worker.set_onmessage(None);
        self.worker.set_onerror(None);
        self.worker.terminate();
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum WorkerState {
    Loading,
    Ready,
    Running,
    Stopped,
    Error,
}
impl WorkerState {
    fn as_str(self) -> &'static str {
        match self {
            Self::Loading => "loading",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Stopped => "stopped",
            Self::Error => "error",
        }
    }
}
struct State {
    worker: Option<WorkerHandle>,
    generation: u32,
    request: u32,
    active: Option<u32>,
    worker_state: WorkerState,
    current: Program,
    dirty: bool,
    error_line: Option<usize>,
    done: BTreeSet<u32>,
    history: Vec<String>,
    find: Option<u32>,
}
impl State {
    fn new() -> Self {
        Self {
            worker: None,
            generation: 0,
            request: 0,
            active: None,
            worker_state: WorkerState::Loading,
            current: Program::Example(&content::EXAMPLES[0]),
            dirty: false,
            error_line: None,
            done: BTreeSet::new(),
            history: Vec::new(),
            find: None,
        }
    }
}
thread_local! {static STATE:RefCell<State>=RefCell::new(State::new());}
fn current() -> Program {
    STATE.with(|s| s.borrow().current)
}
fn set_status(t: &str, state: WorkerState) {
    text("engineStatus", t);
    let el = get("engineStatus");
    attr(&el, "data-state", state.as_str());
    let _ = el.style().set_property(
        "color",
        if state == WorkerState::Error {
            "var(--danger)"
        } else {
            "var(--accent)"
        },
    );
}
fn update_controls() {
    let state = STATE.with(|s| s.borrow().worker_state);
    let ready = state == WorkerState::Ready;
    let running = state == WorkerState::Running;
    let error = state == WorkerState::Error;
    // A natively disabled button loses keyboard focus, so while running use aria-disabled.
    for id in ["checkBtn", "runBtn"] {
        let btn = button(id);
        btn.set_disabled(!ready && !running);
        attr(&btn, "aria-disabled", if ready { "false" } else { "true" });
    }
    button("stopBtn").set_disabled(!running);
    let retry = button("retryBtn");
    retry.set_hidden(!error);
    retry.set_disabled(!error);
}
fn spawn_worker() {
    let generation = STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.worker.take();
        s.generation = s.generation.wrapping_add(1);
        s.worker_state = WorkerState::Loading;
        s.active = None;
        s.generation
    });
    update_controls();
    set_status("Loading WebAssembly…", WorkerState::Loading);
    let opts = WorkerOptions::new();
    opts.set_type(WorkerType::Module);
    let worker = match Worker::new_with_options("./src/ui-worker.js", &opts) {
        Ok(w) => w,
        Err(_) => {
            STATE.with(|s| s.borrow_mut().worker_state = WorkerState::Error);
            update_controls();
            set_status("Worker error — click Retry", WorkerState::Error);
            term(
                "term-error",
                "Could not start WebAssembly worker. Click Retry to try again.",
                None,
            );
            return;
        }
    };
    let message = Closure::<dyn FnMut(MessageEvent)>::new(move |event: MessageEvent| {
        if STATE.with(|s| s.borrow().generation) != generation {
            return;
        }
        handle_message(event.data());
    });
    let error = Closure::<dyn FnMut(ErrorEvent)>::new(move |e: ErrorEvent| {
        if STATE.with(|s| s.borrow().generation) != generation {
            return;
        }
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.active = None;
            s.worker_state = WorkerState::Error;
        });
        update_controls();
        set_status("Worker error — click Retry", WorkerState::Error);
        term(
            "term-error",
            &format!("Worker error: {} Click Retry to restart.", e.message()),
            None,
        );
    });
    worker.set_onmessage(Some(message.as_ref().unchecked_ref()));
    worker.set_onerror(Some(error.as_ref().unchecked_ref()));
    STATE.with(|s| {
        s.borrow_mut().worker = Some(WorkerHandle {
            worker,
            _message: message,
            _error: error,
        })
    });
}
fn handle_message(data: JsValue) {
    let action = string(&data, "action");
    let ok = boolean(&data, "ok");
    let msg = string(&data, "message");
    if action == "init" {
        let next_state = if ok {
            WorkerState::Ready
        } else {
            WorkerState::Error
        };
        STATE.with(|s| s.borrow_mut().worker_state = next_state);
        update_controls();
        set_status(
            if ok {
                "Rust/WASM ready"
            } else {
                "WASM failed to load — click Retry"
            },
            next_state,
        );
        if !ok {
            term("term-error", &msg, None);
        }
        return;
    }
    let id = number(&data, "id");
    if id.is_none() || id != STATE.with(|s| s.borrow().active) {
        return;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.active = None;
        s.worker_state = WorkerState::Ready;
    });
    update_controls();
    set_status("Rust/WASM ready", WorkerState::Ready);
    let output = string(&data, "output");
    if action == "run" && !output.is_empty() {
        term(
            "term-output",
            output.strip_suffix('\n').unwrap_or(&output),
            None,
        );
    }
    if ok {
        STATE.with(|s| s.borrow_mut().error_line = None);
        term(
            "term-ok",
            if action == "run" {
                "Program finished."
            } else {
                "Check passed. No steps ran."
            },
            None,
        );
    } else {
        let line = error_line(&msg);
        STATE.with(|s| s.borrow_mut().error_line = line);
        term("term-error", &msg, line);
    }
    if (action == "check" || !ok)
        && textarea("codeEditor")
            .value()
            .lines()
            .any(|l| l.trim_start().starts_with("\x60\x60\x60"))
    {
        term(
            "term-status",
            "Tip: This code contains Markdown code fences. Remove those lines if you pasted from an AI chat.",
            None,
        );
    }
    render_editor();
}
fn error_line(s: &str) -> Option<usize> {
    s.strip_prefix("Line ")?.split_once(':')?.0.parse().ok()
}
fn term(class: &str, t: &str, jump: Option<usize>) {
    STATE.with(|s| s.borrow_mut().history.push(t.into()));
    let el = element("div", &format!("term-line {class}"), t);
    if let Some(n) = jump {
        let btn = element("button", "term-jump", &format!("Jump to line {n}"));
        attr(&btn, "type", "button");
        attr(&btn, "data-jump", &n.to_string());
        append(&el, &element("br", "", ""));
        append(&el, &btn);
    }
    let terminal = get("terminal");
    append(&terminal, &el);
    terminal.set_scroll_top(terminal.scroll_height());
}
fn clear_output() {
    STATE.with(|s| s.borrow_mut().history.clear());
    clear(&get("terminal"));
}
fn run_action(action: &str) {
    let request = STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.worker_state != WorkerState::Ready || s.active.is_some() {
            return None;
        }
        s.request = s.request.wrapping_add(1);
        let id = s.request;
        s.active = Some(id);
        s.worker_state = WorkerState::Running;
        Some(id)
    });
    let Some(id) = request else {
        return;
    };
    // Read host strings without converting oversized data to WebAssembly memory.
    let source_result = ingress::source(&ingress::get_text(&textarea("codeEditor"), "value"));
    let input_result = if action == "run" {
        ingress::answers(&ingress::get_text(&textarea("inputLines"), "value"))
    } else {
        Ok(String::new())
    };
    let (source, input) = match source_result.and_then(|s| input_result.map(|i| (s, i))) {
        Ok(v) => v,
        Err(message) => {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.active = None;
                s.worker_state = WorkerState::Ready;
            });
            clear_output();
            update_controls();
            set_status("Rust/WASM ready", WorkerState::Ready);
            term("term-error", message, None);
            return;
        }
    };
    clear_output();
    update_controls();
    set_status(
        if action == "check" {
            "Checking…"
        } else {
            "Running…"
        },
        WorkerState::Running,
    );
    if action == "run" && !input.trim().is_empty() {
        term("term-input", &format!("Input lines:\n{input}"), None);
    }
    term(
        "term-status",
        if action == "check" {
            "Checking program."
        } else {
            "Running program."
        },
        None,
    );
    let data = js_sys::Object::new();
    field(&data, "id", &id.into());
    field(&data, "action", &action.into());
    field(&data, "source", &source.into());
    field(&data, "input", &input.into());
    let posted = STATE.with(|s| {
        s.borrow()
            .worker
            .as_ref()
            .is_some_and(|w| w.worker.post_message(&data).is_ok())
    });
    if !posted {
        STATE.with(|s| {
            let mut s = s.borrow_mut();
            s.active = None;
            s.worker_state = WorkerState::Error;
        });
        update_controls();
        set_status("Worker error — click Retry", WorkerState::Error);
        term(
            "term-error",
            "Could not send program to worker. Click Retry to restart.",
            None,
        );
    }
    if window()
        .match_media("(max-width: 960px)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
    {
        mobile_pane("output");
    }
}
fn stop() {
    if STATE.with(|s| s.borrow().active.is_none()) {
        return;
    }
    STATE.with(|s| s.borrow_mut().worker_state = WorkerState::Stopped);
    set_status("Stopped — restarting worker…", WorkerState::Stopped);
    spawn_worker();
    term(
        "term-status",
        "Execution stopped. Worker restarted cleanly.",
        None,
    );
}
fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count().min(u32::MAX as usize) as u32
}
fn byte_at(s: &str, n: u32) -> usize {
    let mut units = 0;
    for (i, ch) in s.char_indices() {
        if units >= n {
            return i;
        }
        units += ch.len_utf16() as u32;
        if units > n {
            return i;
        }
    }
    s.len()
}
fn cursor() -> (usize, usize) {
    let ta = textarea("codeEditor");
    let value = ta.value();
    let n = ta.selection_start().ok().flatten().unwrap_or(0);
    let before = &value[..byte_at(&value, n)];
    (
        before.split('\n').count(),
        utf16_len(before.rsplit('\n').next().unwrap_or("")) as usize + 1,
    )
}
fn render_editor() {
    let ta = textarea("codeEditor");
    let Ok(source) = ingress::source(&ingress::get_text(&ta, "value")) else {
        clear(&get("gutter"));
        clear(&get("highlightCode"));
        text("cursorStatus", "Program exceeds browser host budget");
        return;
    };
    let (line, col) = cursor();
    let error = STATE.with(|s| s.borrow().error_line);
    let gutter = document().create_document_fragment();
    let code = document().create_document_fragment();
    for (i, value) in source.split('\n').enumerate() {
        let n = i + 1;
        let g = element("span", "gutter-line", &n.to_string());
        toggle(&g, "active", n == line);
        toggle(&g, "error", Some(n) == error);
        append(&gutter, &g);
        let row = element("span", "code-line", "");
        toggle(&row, "active", n == line);
        toggle(&row, "error", Some(n) == error);
        for tok in highlight::tokenize_line(value) {
            if tok.kind == "plain" {
                append(&row, &document().create_text_node(&tok.text));
            } else {
                append(
                    &row,
                    &element("span", &format!("tok-{}", tok.kind), &tok.text),
                );
            }
        }
        append(&row, &document().create_text_node("\n"));
        append(&code, &row);
    }
    let g = get("gutter");
    let h = get("highlightCode");
    clear(&g);
    clear(&h);
    append(&g, &gutter);
    append(&h, &code);
    sync_scroll();
    text("cursorStatus", &format!("Ln {line}, Col {col}"));
}
fn sync_scroll() {
    let ta = textarea("codeEditor");
    get("highlightLayer").set_scroll_top(ta.scroll_top());
    get("highlightLayer").set_scroll_left(ta.scroll_left());
    get("gutter").set_scroll_top(ta.scroll_top());
}
fn jump(n: usize) {
    let ta = textarea("codeEditor");
    let value = ta.value();
    let lines = value.split('\n').collect::<Vec<_>>();
    let n = n.clamp(1, lines.len());
    let offset = lines
        .iter()
        .take(n - 1)
        .map(|s| utf16_len(s) + 1)
        .sum::<u32>();
    let _ = ta.focus();
    let _ = ta.set_selection_range(offset, offset + utf16_len(lines[n - 1]));
    mobile_pane("editor");
    render_editor();
}
fn mobile_pane(name: &str) {
    attr(&get("workspace"), "data-mobile-pane", name);
    for b in all(".tab-btn") {
        toggle(
            &b,
            "active",
            b.get_attribute("data-mobile-pane").as_deref() == Some(name),
        );
    }
}
fn confirm_replace() -> bool {
    !STATE.with(|s| s.borrow().dirty)
        || window()
            .confirm_with_message("Replace your unsaved edits with the selected program?")
            .unwrap_or(false)
}
fn save_draft() {
    if input("autosaveToggle").checked()
        && let Ok(source) = ingress::source(&ingress::get_text(&textarea("codeEditor"), "value"))
    {
        storage_set(DRAFT, &source);
    }
}
fn load(program: Program, force: bool) -> bool {
    if !force && !confirm_replace() {
        return false;
    }
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.current = program;
        s.dirty = false;
        s.error_line = None;
    });
    reset_find();
    textarea("codeEditor").set_value(program.code());
    textarea("inputLines").set_value(program.input());
    if let Program::Example(e) = program {
        select("exampleSelect").set_value(e.id);
    }
    save_draft();
    clear_output();
    term(
        "term-status",
        &format!("Loaded \"{}\". Click Check or Run.", program.title()),
        None,
    );
    render_editor();
    mobile_pane("editor");
    true
}
fn font(size: u32) {
    if (12..=22).contains(&size) {
        let _ = root()
            .style()
            .set_property("--editor-size", &format!("{size}px"));
        input("fontSizeRange").set_value(&size.to_string());
        text("fontSizeValue", &format!("{size}px"));
        storage_set(FONT, &size.to_string());
    }
}
fn save_progress() {
    let progress = STATE.with(|s| {
        s.borrow()
            .done
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",")
    });
    storage_set(PROGRESS, &format!("[{progress}]"));
}
fn storage() {
    theme(THEME);
    if let Some(n) = storage_get(FONT).and_then(|v| v.parse().ok()) {
        font(n);
    }
    input("autosaveToggle").set_checked(storage_get(AUTOSAVE).as_deref() != Some("false"));
    if let Some(raw) = storage_get(PROGRESS)
        && let Ok(arr) = js_sys::JSON::parse(&raw)
        && js_sys::Array::is_array(&arr)
    {
        STATE.with(|s| {
            s.borrow_mut().done = js_sys::Array::from(&arr)
                .iter()
                .filter_map(|v| v.as_f64().map(|v| v as u32))
                .filter(|id| content::LESSONS.iter().any(|l| l.id == *id))
                .collect()
        });
    }
}
fn action_button(label: &str, class: &str, key: &str, value: &str) -> HtmlElement {
    let b = element("button", class, label);
    attr(&b, "type", "button");
    attr(&b, key, value);
    b
}
fn render_lessons() {
    let panel = get("panelLearn");
    clear(&panel);
    for lesson in content::LESSONS {
        let done = STATE.with(|s| s.borrow().done.contains(&lesson.id));
        let card = element("article", "res-item", "");
        toggle(&card, "done", done);
        let title = element("h3", "res-title", "");
        append(
            &title,
            &element("span", "", &format!("{}. {}", lesson.id, lesson.title)),
        );
        if done {
            append(&title, &element("span", "badge-done", "Done"));
        }
        append(&card, &title);
        append(
            &card,
            &element(
                "p",
                "res-desc",
                &format!("{} Exercise: {}", lesson.explanation, lesson.exercise),
            ),
        );
        append(
            &card,
            &element(
                "div",
                "res-meta",
                &format!("Expected: {} | Hint: {}", lesson.expected, lesson.hint),
            ),
        );
        let actions = element("div", "res-actions", "");
        append(
            &actions,
            &action_button(
                "Load lesson",
                "btn btn-secondary btn-sm",
                "data-load-lesson",
                &lesson.id.to_string(),
            ),
        );
        append(
            &actions,
            &action_button(
                if done {
                    "Mark incomplete"
                } else {
                    "Mark complete"
                },
                "btn btn-ghost btn-sm",
                "data-toggle-lesson",
                &lesson.id.to_string(),
            ),
        );
        append(&card, &actions);
        append(&panel, &card);
    }
}
fn render_gallery() {
    let panel = get("panelGallery");
    clear(&panel);
    let mut categories = Vec::new();
    for ex in content::EXAMPLES {
        if !categories.contains(&ex.category) {
            categories.push(ex.category);
        }
    }
    for cat in categories {
        append(&panel, &element("div", "cat-heading", cat));
        for ex in content::EXAMPLES.iter().filter(|e| e.category == cat) {
            let card = element("article", "res-item", "");
            append(&card, &element("h3", "res-title", ex.title));
            append(&card, &element("div", "res-meta", ex.difficulty));
            append(
                &card,
                &element(
                    "p",
                    "res-desc",
                    &format!("{} {}", ex.description, ex.expected),
                ),
            );
            append(
                &card,
                &action_button(
                    "Load example",
                    "btn btn-secondary btn-sm",
                    "data-load-example",
                    ex.id,
                ),
            );
            append(&panel, &card);
        }
    }
}
fn render_ai() {
    let panel = get("panelAi");
    clear(&panel);
    let intro = element("article", "res-item", "");
    append(
        &intro,
        &element("h3", "res-title", "Prompt for AI assistants"),
    );
    append(&intro, &element("p", "res-desc", content::AI_INTRO));
    append(
        &intro,
        &element("pre", "res-code", content::AI_PROMPT_TEMPLATE),
    );
    append(
        &intro,
        &action_button(
            "Copy prompt",
            "btn btn-primary btn-sm",
            "data-copy-prompt",
            "",
        ),
    );
    append(&panel, &intro);
    let tips = element("article", "res-item", "");
    append(
        &tips,
        &element("h3", "res-title", "Common AI mistakes to check"),
    );
    let list = element("ul", "res-desc", "");
    for tip in content::AI_TIPS {
        append(&list, &element("li", "", tip));
    }
    append(&tips, &list);
    append(&panel, &tips);
}
fn reset_find() {
    STATE.with(|s| s.borrow_mut().find = None);
    text("findStatus", "");
}
fn find_navigate(direction: find::Direction) {
    let q = input("findInput").value();
    if q.is_empty() {
        reset_find();
        return;
    }
    let ta = textarea("codeEditor");
    let val = ta.value();
    let matches = find::matches(&val, &q);
    let current = STATE.with(|s| s.borrow().find);
    let Some(selection) = find::navigate(&matches, current, direction) else {
        STATE.with(|s| s.borrow_mut().find = None);
        text("findStatus", find::NO_MATCHES);
        return;
    };
    STATE.with(|s| s.borrow_mut().find = Some(selection.start));
    let _ = ta.focus();
    let _ = ta.set_selection_range(selection.start, selection.end);
    text("findStatus", &selection.label());
    render_editor();
}
fn mark_dirty() {
    STATE.with(|s| s.borrow_mut().dirty = true);
    reset_find();
    save_draft();
    render_editor();
}
fn editor_key(e: KeyboardEvent) {
    let ta = textarea("codeEditor");
    let value = ta.value();
    let start = ta.selection_start().ok().flatten().unwrap_or(0);
    let end = ta.selection_end().ok().flatten().unwrap_or(start);
    let a = byte_at(&value, start);
    let b = byte_at(&value, end);
    let line_start = value[..a].rfind('\n').map_or(0, |i| i + 1);
    match e.key().as_str() {
        "Tab" => {
            e.prevent_default();
            if e.shift_key() {
                let strip = value[line_start..]
                    .bytes()
                    .take(4)
                    .take_while(|b| *b == b' ')
                    .count();
                if strip > 0 {
                    ta.set_value(&format!(
                        "{}{}",
                        &value[..line_start],
                        &value[line_start + strip..]
                    ));
                    let floor = utf16_len(&value[..line_start]);
                    let _ = ta.set_selection_range(
                        start.saturating_sub(strip as u32).max(floor),
                        end.saturating_sub(strip as u32).max(floor),
                    );
                }
            } else {
                ta.set_value(&format!("{}    {}", &value[..a], &value[b..]));
                let _ = ta.set_selection_range(start + 4, start + 4);
            }
            mark_dirty();
        }
        "Enter" => {
            e.prevent_default();
            let current = &value[line_start..a];
            let mut indent = current
                .chars()
                .take_while(|c| c.is_whitespace())
                .collect::<String>();
            if content::should_indent_after(current) {
                indent.push_str("    ");
            }
            ta.set_value(&format!("{}\n{}{}", &value[..a], indent, &value[b..]));
            let pos = start + 1 + utf16_len(&indent);
            let _ = ta.set_selection_range(pos, pos);
            mark_dirty();
        }
        _ => {}
    }
}
fn is_mac_platform() -> bool {
    let navigator = window().navigator();
    let platform = navigator
        .platform()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let ua = navigator
        .user_agent()
        .unwrap_or_default()
        .to_ascii_lowercase();
    platform.contains("mac") || ua.contains("macintosh") || ua.contains("mac os x")
}
fn set_shortcuts_open(open: bool, restore_focus: bool) {
    let panel = get("shortcutsPanel");
    let btn = get("shortcutsBtn");
    panel.set_hidden(!open);
    attr(&btn, "aria-expanded", if open { "true" } else { "false" });
    if open {
        let _ = get("shortcutsCloseBtn").focus();
    } else if restore_focus {
        let _ = btn.focus();
    }
}
fn wire() {
    let run_shortcut = if is_mac_platform() {
        "Cmd+Enter"
    } else {
        "Ctrl+Enter"
    };
    text("runShortcutKey", run_shortcut);
    attr(
        &get("runBtn"),
        "title",
        &format!("Check and run program ({run_shortcut})"),
    );
    event_id("shortcutsBtn", "click", |_| {
        let open = get("shortcutsPanel").hidden();
        set_shortcuts_open(open, true);
    });
    event_id("shortcutsCloseBtn", "click", |_| {
        set_shortcuts_open(false, true)
    });
    event_id("checkBtn", "click", |_| run_action("check"));
    event_id("runBtn", "click", |_| run_action("run"));
    event_id("stopBtn", "click", |_| stop());
    event_id("retryBtn", "click", |_| spawn_worker());
    event_id("exampleSelect", "change", |_| {
        let id = select("exampleSelect").value();
        if !content::EXAMPLES
            .iter()
            .find(|e| e.id == id)
            .is_some_and(|e| load(Program::Example(e), false))
            && let Program::Example(e) = current()
        {
            select("exampleSelect").set_value(e.id);
        }
    });
    event_id("themeBtn", "click", |_| toggle_theme(THEME));
    event_id("settingsBtn", "click", |_| {
        let panel = get("settingsPanel");
        let hidden = !panel.hidden();
        panel.set_hidden(hidden);
        attr(&get("settingsBtn"), "aria-expanded", &(!hidden).to_string());
    });
    event_id("fontSizeRange", "input", |_| {
        if let Ok(n) = input("fontSizeRange").value().parse() {
            font(n);
        }
    });
    event_id("autosaveToggle", "change", |_| {
        storage_set(AUTOSAVE, &input("autosaveToggle").checked().to_string());
        save_draft();
    });
    event_id("clearDraftBtn", "click", |_| {
        storage_remove(DRAFT);
        term(
            "term-status",
            "Saved draft deleted from this browser.",
            None,
        );
    });
    event_id("clearProgressBtn", "click", |_| {
        STATE.with(|s| s.borrow_mut().done.clear());
        save_progress();
        render_lessons();
        render_syntax_reference();
        term("term-status", "Lesson progress cleared.", None);
    });
    event_id("findBtn", "click", |_| {
        let bar = get("findBar");
        let open = bar.hidden();
        bar.set_hidden(!open);
        attr(&get("findBtn"), "aria-expanded", &open.to_string());
        if open {
            let _ = input("findInput").focus();
        }
    });
    event_id("findCloseBtn", "click", |_| {
        get("findBar").set_hidden(true);
        attr(&get("findBtn"), "aria-expanded", "false");
    });
    event_id("findPrevBtn", "click", |_| {
        find_navigate(find::Direction::Previous)
    });
    event_id("findNextBtn", "click", |_| {
        find_navigate(find::Direction::Next)
    });
    event_id("findInput", "input", |_| reset_find());
    event_id("findInput", "keydown", |e| {
        let k: KeyboardEvent = e.unchecked_into();
        if k.key() == "Enter" {
            k.prevent_default();
            let direction = if k.shift_key() {
                find::Direction::Previous
            } else {
                find::Direction::Next
            };
            find_navigate(direction);
        }
    });
    event_id("copyCodeBtn", "click", |_| {
        copy(textarea("codeEditor").value(), |ok| {
            term(
                "term-status",
                if ok {
                    "Code copied to clipboard."
                } else {
                    "Could not copy automatically. Select code and press Ctrl+C."
                },
                None,
            )
        })
    });
    event_id("downloadBtn", "click", |_| {
        download(
            &format!("{}.vilok", current().id()),
            &textarea("codeEditor").value(),
        )
    });
    event_id("resetExampleBtn", "click", |_| {
        load(current(), false);
    });
    event_id("clearEditorBtn", "click", |_| {
        if confirm_replace() {
            textarea("codeEditor").set_value("");
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                s.error_line = None;
                s.dirty = false;
            });
            reset_find();
            save_draft();
            render_editor();
        }
    });
    event_id("wrapOutputBtn", "click", |_| {
        let btn = get("wrapOutputBtn");
        let terminal = get("terminal");
        let wrap = btn.get_attribute("aria-pressed").as_deref() != Some("true");
        toggle(&terminal, "no-wrap", !wrap);
        attr(&btn, "aria-pressed", if wrap { "true" } else { "false" });
        btn.set_text_content(Some(if wrap { "Wrap: On" } else { "Wrap: Off" }));
    });
    event_id("copyOutputBtn", "click", |_| {
        copy(STATE.with(|s| s.borrow().history.join("\n")), |ok| {
            term(
                "term-status",
                if ok {
                    "Output copied to clipboard."
                } else {
                    "Could not copy output automatically."
                },
                None,
            )
        })
    });
    event_id("clearOutputBtn", "click", |_| clear_output());
    event_id("codeEditor", "input", |_| mark_dirty());
    event_id("codeEditor", "scroll", |_| sync_scroll());
    event_id("codeEditor", "click", |_| render_editor());
    event_id("codeEditor", "keyup", |_| render_editor());
    event_id("codeEditor", "keydown", |e| editor_key(e.unchecked_into()));
    event(&document(), "click", |e| {
        if let Some(b) = closest(&e, ".tab-btn")
            && let Some(p) = b.get_attribute("data-mobile-pane")
        {
            mobile_pane(&p);
        }
        if let Some(b) = closest(&e, "[data-jump]")
            && let Some(n) = b.get_attribute("data-jump").and_then(|n| n.parse().ok())
        {
            jump(n);
        }
        if let Some(b) = closest(&e, "[data-load-lesson]")
            && let Some(id) = b
                .get_attribute("data-load-lesson")
                .and_then(|n| n.parse::<u32>().ok())
            && let Some(l) = content::LESSONS.iter().find(|l| l.id == id)
        {
            load(Program::Lesson(l), false);
        }
        if let Some(b) = closest(&e, "[data-toggle-lesson]")
            && let Some(id) = b
                .get_attribute("data-toggle-lesson")
                .and_then(|n| n.parse::<u32>().ok())
        {
            STATE.with(|s| {
                let mut s = s.borrow_mut();
                if !s.done.remove(&id) {
                    s.done.insert(id);
                }
            });
            save_progress();
            render_lessons();
            render_syntax_reference();
        }
        if let Some(b) = closest(&e, "[data-load-example]")
            && let Some(id) = b.get_attribute("data-load-example")
            && let Some(ex) = content::EXAMPLES.iter().find(|e| e.id == id)
        {
            load(Program::Example(ex), false);
        }
        if let Some(b) = closest(&e, "[data-copy-prompt]") {
            copy(content::AI_PROMPT_TEMPLATE.into(), move |ok| {
                if ok {
                    temporarily(b, "Copied!", "Copy prompt".into());
                } else {
                    b.set_text_content(Some("Select & copy manually"));
                }
            });
        }
    });
    const TABS: [(&str, &str); 4] = [
        ("tabLearn", "panelLearn"),
        ("tabGallery", "panelGallery"),
        ("tabSyntax", "panelSyntax"),
        ("tabAi", "panelAi"),
    ];
    for (id, _) in TABS {
        event_id(id, "click", move |_| {
            for (tab, panel) in TABS {
                let active = tab == id;
                toggle(&get(tab), "active", active);
                attr(&get(tab), "aria-selected", &active.to_string());
                get(panel).set_hidden(!active);
            }
        });
    }
    event(&document(), "keydown", |e| {
        let k: KeyboardEvent = e.unchecked_into();
        if (k.ctrl_key() || k.meta_key()) && k.key() == "Enter" {
            k.prevent_default();
            run_action("run");
        } else if k.key() == "F8" {
            k.prevent_default();
            run_action("check");
        } else if k.key() == "Escape" {
            if STATE.with(|s| s.borrow().active.is_some()) {
                k.prevent_default();
                stop();
            } else if !get("shortcutsPanel").hidden() {
                k.prevent_default();
                set_shortcuts_open(false, true);
            }
        }
    });
}
pub fn start() {
    storage();
    let s = select("exampleSelect");
    clear(&s);
    for example in content::EXAMPLES {
        let opt = element("option", "", example.title);
        attr(&opt, "value", example.id);
        append(&s, &opt);
    }
    render_lessons();
    render_syntax_reference();
    render_gallery();
    render_ai();
    wire();
    let query = params();
    let request = query
        .get("example")
        .and_then(|id| {
            content::EXAMPLES
                .iter()
                .find(|e| e.id == id)
                .map(Program::Example)
        })
        .or_else(|| {
            query
                .get("lesson")
                .and_then(|id| id.parse::<u32>().ok())
                .and_then(|id| {
                    content::LESSONS
                        .iter()
                        .find(|l| l.id == id)
                        .map(Program::Lesson)
                })
        });
    if let Some(p) = request {
        load(p, true);
    } else if let Some(draft) = input("autosaveToggle")
        .checked()
        .then(|| storage_get(DRAFT))
        .flatten()
        .filter(|s| !s.is_empty())
    {
        textarea("codeEditor").set_value(&draft);
        textarea("inputLines").set_value(current().input());
        render_editor();
        term(
            "term-status",
            "Restored your saved draft. Click Run to execute.",
            None,
        );
    } else {
        load(current(), true);
    }
    spawn_worker();
}

#[derive(Clone, Copy)]
struct SyntaxEntry {
    category: &'static str,
    title: &'static str,
    status: &'static str,
    snippet: &'static str,
    note: &'static str,
}

const SYNTAX_REFERENCE: &[SyntaxEntry] = &[
    SyntaxEntry {
        category: "Variables & IO",
        title: "Store and print values",
        status: "Approved",
        snippet: "set name to \"ViLok\"\nshow name",
        note: "Assign values with set ... to and print with show.",
    },
    SyntaxEntry {
        category: "Variables & IO",
        title: "Ask for user input",
        status: "Approved",
        snippet: "ask for text as answer",
        note: "Reads one line from Input lines upfront.",
    },
    SyntaxEntry {
        category: "Control Flow",
        title: "Conditional branch",
        status: "Approved",
        snippet: "set x to 1\nif x is 1\n  show \"one\"\notherwise\n  show \"other\"\nend if",
        note: "Always close blocks with matching end keyword.",
    },
    SyntaxEntry {
        category: "Control Flow",
        title: "Count loop",
        status: "Approved",
        snippet: "count from 1 to 3 as i\n  show i\nend count",
        note: "Repeats with an explicit loop variable.",
    },
    SyntaxEntry {
        category: "Collections & Functions",
        title: "Reusable task",
        status: "Approved",
        snippet: "task double using amount as number\n  give back amount * 2\nend task",
        note: "Define named tasks with explicit parameters.",
    },
    SyntaxEntry {
        category: "Collections & Functions",
        title: "Lists",
        status: "Approved",
        snippet: "set items to list of \"a\", \"b\", \"c\"",
        note: "Ordered collection of values.",
    },
    SyntaxEntry {
        category: "Candidate",
        title: "Formatting & units prototypes",
        status: "Candidate",
        snippet: "// Proposal-only prototypes; not active syntax",
        note: "Do not use in playground programs until formally approved.",
    },
];

fn syntax_entry_matches(entry: &SyntaxEntry, category: &str, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    let cat_ok =
        category.eq_ignore_ascii_case("all") || entry.category.eq_ignore_ascii_case(category);
    let q_ok = q.is_empty()
        || format!(
            "{} {} {} {} {}",
            entry.category, entry.title, entry.status, entry.snippet, entry.note
        )
        .to_lowercase()
        .contains(&q);
    cat_ok && q_ok
}

fn render_syntax_items(list_el: &Element, category: &str, query: &str) {
    clear(list_el);
    let q = query.trim().to_lowercase();
    let mut shown = 0usize;
    for entry in SYNTAX_REFERENCE {
        let cat_ok =
            category.eq_ignore_ascii_case("all") || entry.category.eq_ignore_ascii_case(category);
        let q_ok = q.is_empty()
            || format!(
                "{} {} {} {} {}",
                entry.category, entry.title, entry.status, entry.snippet, entry.note
            )
            .to_lowercase()
            .contains(&q);
        if !cat_ok || !q_ok {
            continue;
        }
        shown += 1;
        let card = element("article", "res-item", "");
        append(&card, &element("h3", "res-title", entry.title));
        append(
            &card,
            &element(
                "div",
                "res-meta",
                &format!("{} · {}", entry.category, entry.status),
            ),
        );
        append(&card, &element("pre", "res-code", entry.snippet));
        append(&card, &element("p", "res-desc", entry.note));
        append(list_el, &card);
    }
    if shown == 0 {
        let empty = element("article", "res-item", "");
        append(&empty, &element("h3", "res-title", "No matching syntax"));
        append(
            &empty,
            &element(
                "p",
                "res-desc",
                "Try another keyword or switch category to All.",
            ),
        );
        append(list_el, &empty);
    }
}

fn render_syntax_reference() {
    let Some(panel) = optional("panelSyntax") else {
        return;
    };
    clear(&panel);
    let search_wrap = element("div", "res-item", "");
    let label = element("label", "res-meta", "Filter approved syntax");
    attr(&label, "for", "syntaxSearchInput");
    let search_inp = element("input", "input-lines", "");
    attr(&search_inp, "id", "syntaxSearchInput");
    attr(&search_inp, "type", "search");
    attr(
        &search_inp,
        "placeholder",
        "Search syntax (e.g. if, task, ask)...",
    );
    append(&search_wrap, &label);
    append(&search_wrap, &search_inp);
    append(&panel, &search_wrap);

    let list_el = element("div", "", "");
    attr(&list_el, "id", "syntaxList");
    append(&panel, &list_el);

    let cat_label = element("label", "res-meta", "Category");
    attr(&cat_label, "for", "syntaxCategorySelect");
    let cat_sel = element("select", "search-input", "");
    attr(&cat_sel, "id", "syntaxCategorySelect");
    let mut cats = vec!["All"];
    for entry in SYNTAX_REFERENCE {
        if !cats.contains(&entry.category) {
            cats.push(entry.category);
        }
    }
    for cat in cats {
        let opt = element("option", "", cat);
        attr(&opt, "value", cat);
        append(&cat_sel, &opt);
    }
    append(&panel, &cat_label);
    append(&panel, &cat_sel);
    render_syntax_items(&list_el, "All", "");
    let list_clone_q = list_el.clone();
    event(&search_inp, "input", move |_| {
        let q = input("syntaxSearchInput").value();
        let cat = optional("syntaxCategorySelect")
            .map(|v| v.unchecked_into::<HtmlSelectElement>().value())
            .unwrap_or_else(|| "All".to_string());
        render_syntax_items(&list_clone_q, &cat, &q);
    });
    let list_clone_c = list_el.clone();
    event(&cat_sel, "change", move |_| {
        let q = input("syntaxSearchInput").value();
        let cat = optional("syntaxCategorySelect")
            .map(|v| v.unchecked_into::<HtmlSelectElement>().value())
            .unwrap_or_else(|| "All".to_string());
        render_syntax_items(&list_clone_c, &cat, &q);
    });
}

#[cfg(test)]
fn eval_syntax_filter(items: &[(&str, &str, &str)], query: &str, category: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    items
        .iter()
        .enumerate()
        .filter(|(_, (cat, title, snippet))| {
            let cat_ok = category.eq_ignore_ascii_case("all") || cat.eq_ignore_ascii_case(category);
            let text_ok = q.is_empty()
                || title.to_lowercase().contains(&q)
                || snippet.to_lowercase().contains(&q);
            cat_ok && text_ok
        })
        .map(|(idx, _)| idx)
        .collect()
}

#[cfg(test)]
mod syntax_reference_tests {
    use super::eval_syntax_filter;

    #[test]
    fn filters_by_category_query_zero_results_and_reset() {
        let items = [
            ("output", "Show value", "show \"Hello\""),
            ("variables", "Bind variable", "set count to 1"),
            ("control", "Conditional", "when count > 0"),
        ];

        // Unfiltered
        assert_eq!(eval_syntax_filter(&items, "", "all"), vec![0, 1, 2]);
        // Combined category + query
        assert_eq!(eval_syntax_filter(&items, "count", "variables"), vec![1]);
        // Zero results
        assert_eq!(
            eval_syntax_filter(&items, "hello", "control"),
            Vec::<usize>::new()
        );
        // Reset
        assert_eq!(eval_syntax_filter(&items, "", "all"), vec![0, 1, 2]);
    }
}
