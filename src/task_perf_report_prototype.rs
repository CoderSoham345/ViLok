//! Isolated, safe-Rust bounded hierarchical task-performance report prototype (#426).
//! Zero external dependencies, zero unsafe, no wall-clock measurements, no raw user input.
//!
//! Summarizes read-only logical step counts, call counts, and nested call paths over
//! bounded trace events while preserving redaction and deterministic ordering.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

pub const DEFAULT_MAX_EVENTS: usize = 4_096;
pub const DEFAULT_MAX_DEPTH: usize = 64;
pub const DEFAULT_MAX_TASKS: usize = 128;
pub const DEFAULT_MAX_PATHS: usize = 256;
pub const DEFAULT_MAX_NAME_BYTES: usize = 64;
pub const DEFAULT_MAX_PATH_BYTES: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReportLimits {
    pub max_events: usize,
    pub max_depth: usize,
    pub max_tasks: usize,
    pub max_paths: usize,
    pub max_name_bytes: usize,
    pub max_path_bytes: usize,
}

impl Default for ReportLimits {
    fn default() -> Self {
        Self {
            max_events: DEFAULT_MAX_EVENTS,
            max_depth: DEFAULT_MAX_DEPTH,
            max_tasks: DEFAULT_MAX_TASKS,
            max_paths: DEFAULT_MAX_PATHS,
            max_name_bytes: DEFAULT_MAX_NAME_BYTES,
            max_path_bytes: DEFAULT_MAX_PATH_BYTES,
        }
    }
}

/// Redacted logical trace event referencing task names and step counts only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskTraceEvent {
    Enter { task_name: String },
    Exit { task_name: String },
    Step { count: u64 },
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskPerfSummary {
    pub task_name: String,
    pub call_count: u64,
    pub inclusive_steps: u64,
    pub exclusive_steps: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallPathSummary {
    /// Human-readable path joined with `>`. Aggregation uses `path_segments`
    /// so task names containing `>` never collide.
    pub path: String,
    pub path_segments: Vec<String>,
    pub call_count: u64,
    pub inclusive_steps: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskPerfReport {
    pub tasks: Vec<TaskPerfSummary>,
    pub call_paths: Vec<CallPathSummary>,
    pub total_steps: u64,
    pub events_processed: usize,
    pub unclosed_frames: usize,
    pub truncated: bool,
    pub error_events: u64,
}

struct ActiveFrame {
    task_name: String,
    path_key: Vec<String>,
    path_bytes: usize,
    exclusive_steps: u64,
    inclusive_steps: u64,
}

/// Build a deterministic, bounded performance report from redacted logical trace events.
pub fn build_task_perf_report(
    events: &[TaskTraceEvent],
    trace_truncated: bool,
    limits: ReportLimits,
) -> TaskPerfReport {
    let mut stack: Vec<ActiveFrame> = Vec::new();
    let mut task_stats: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    let mut path_stats: BTreeMap<Vec<String>, (u64, u64)> = BTreeMap::new();
    let mut total_steps = 0u64;
    let mut error_events = 0u64;
    let mut events_processed = 0usize;
    let mut truncated = trace_truncated;

    for event in events {
        if events_processed >= limits.max_events {
            truncated = true;
            break;
        }
        match event {
            TaskTraceEvent::Enter { task_name } => {
                // Stop scanning at the first depth or byte-cap violation so suppressed child
                // steps or nested same-name exits can never corrupt retained parent frames.
                if stack.len() >= limits.max_depth || task_name.len() > limits.max_name_bytes {
                    truncated = true;
                    break;
                }
                let next_path_bytes = if let Some(parent) = stack.last() {
                    parent
                        .path_bytes
                        .saturating_add(1)
                        .saturating_add(task_name.len())
                } else {
                    task_name.len()
                };
                if next_path_bytes > limits.max_path_bytes {
                    truncated = true;
                    break;
                }
                events_processed += 1;
                let mut path_key = stack
                    .last()
                    .map(|parent| parent.path_key.clone())
                    .unwrap_or_default();
                path_key.push(task_name.clone());
                if task_stats.contains_key(task_name) || task_stats.len() < limits.max_tasks {
                    let entry = task_stats.entry(task_name.clone()).or_insert((0, 0, 0));
                    add_checked(&mut entry.0, 1, &mut truncated);
                } else {
                    truncated = true;
                }
                if path_stats.contains_key(&path_key) || path_stats.len() < limits.max_paths {
                    let entry = path_stats.entry(path_key.clone()).or_insert((0, 0));
                    add_checked(&mut entry.0, 1, &mut truncated);
                } else {
                    truncated = true;
                }
                stack.push(ActiveFrame {
                    task_name: task_name.clone(),
                    path_key,
                    path_bytes: next_path_bytes,
                    exclusive_steps: 0,
                    inclusive_steps: 0,
                });
            }
            TaskTraceEvent::Step { count } => {
                events_processed += 1;
                add_checked(&mut total_steps, *count, &mut truncated);
                if let Some(top) = stack.last_mut() {
                    add_checked(&mut top.exclusive_steps, *count, &mut truncated);
                }
                for frame in &mut stack {
                    add_checked(&mut frame.inclusive_steps, *count, &mut truncated);
                }
            }
            TaskTraceEvent::Exit { task_name } => {
                events_processed += 1;
                if stack.last().is_some_and(|f| f.task_name == *task_name) {
                    if let Some(frame) = stack.pop() {
                        record_frame(&frame, &mut task_stats, &mut path_stats, &mut truncated);
                    }
                } else {
                    // Unmatched exit in a malformed/truncated trace is ignored conservatively.
                    truncated = true;
                }
            }
            TaskTraceEvent::Error => {
                events_processed += 1;
                add_checked(&mut error_events, 1, &mut truncated);
            }
        }
    }

    let unclosed_frames = stack.len();
    // Flush any remaining open frames so incomplete/truncated traces still report observed steps.
    while let Some(frame) = stack.pop() {
        record_frame(&frame, &mut task_stats, &mut path_stats, &mut truncated);
    }

    let mut tasks: Vec<TaskPerfSummary> = task_stats
        .into_iter()
        .map(
            |(task_name, (call_count, inclusive_steps, exclusive_steps))| TaskPerfSummary {
                task_name,
                call_count,
                inclusive_steps,
                exclusive_steps,
            },
        )
        .collect();
    tasks.sort_by(|a, b| {
        b.inclusive_steps
            .cmp(&a.inclusive_steps)
            .then_with(|| b.exclusive_steps.cmp(&a.exclusive_steps))
            .then_with(|| b.call_count.cmp(&a.call_count))
            .then_with(|| a.task_name.cmp(&b.task_name))
    });

    let mut call_paths: Vec<CallPathSummary> = path_stats
        .into_iter()
        .map(
            |(path_segments, (call_count, inclusive_steps))| CallPathSummary {
                path: path_segments.join(">"),
                path_segments,
                call_count,
                inclusive_steps,
            },
        )
        .collect();
    call_paths.sort_by(|a, b| {
        b.inclusive_steps
            .cmp(&a.inclusive_steps)
            .then_with(|| b.call_count.cmp(&a.call_count))
            .then_with(|| a.path_segments.cmp(&b.path_segments))
    });

    TaskPerfReport {
        tasks,
        call_paths,
        total_steps,
        events_processed,
        unclosed_frames,
        truncated,
        error_events,
    }
}

/// Saturate a counter explicitly and mark the report truncated so clipped counts
/// are never presented as exact.
fn add_checked(counter: &mut u64, delta: u64, truncated: &mut bool) {
    match counter.checked_add(delta) {
        Some(next) => *counter = next,
        None => {
            *counter = u64::MAX;
            *truncated = true;
        }
    }
}

fn record_frame(
    frame: &ActiveFrame,
    task_stats: &mut BTreeMap<String, (u64, u64, u64)>,
    path_stats: &mut BTreeMap<Vec<String>, (u64, u64)>,
    truncated: &mut bool,
) {
    if let Some(entry) = task_stats.get_mut(&frame.task_name) {
        add_checked(&mut entry.1, frame.inclusive_steps, truncated);
        add_checked(&mut entry.2, frame.exclusive_steps, truncated);
    }
    if let Some(entry) = path_stats.get_mut(&frame.path_key) {
        add_checked(&mut entry.1, frame.inclusive_steps, truncated);
    }
}
