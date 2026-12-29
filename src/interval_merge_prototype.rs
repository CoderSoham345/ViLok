//! Bounded, half-open interval union. Isolated proposal; not interpreter syntax.
#![forbid(unsafe_code)]

use crate::date_prototype::CalendarDate;
use crate::time_prototype::TimeOfDay;

pub const MAX_INTERVALS: usize = 4096;
// Five base units and two units per element for each of 12 merge-sort passes.
pub const MAX_WORK: usize = MAX_INTERVALS * (5 + 2 * 12);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Interval<T> {
    pub start: T,
    pub end: T,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MergeLimits {
    pub max_intervals: usize,
    pub max_work: usize,
}

impl Default for MergeLimits {
    fn default() -> Self {
        Self {
            max_intervals: MAX_INTERVALS,
            max_work: MAX_WORK,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeError {
    TooManyIntervals,
    WorkLimit,
    ReversedInterval { index: usize },
    AllocationFailed,
}

pub fn merge_dates(
    input: &[Interval<CalendarDate>],
    limits: MergeLimits,
) -> Result<Vec<Interval<CalendarDate>>, MergeError> {
    merge(input, limits)
}

pub fn merge_times(
    input: &[Interval<TimeOfDay>],
    limits: MergeLimits,
) -> Result<Vec<Interval<TimeOfDay>>, MergeError> {
    merge(input, limits)
}

fn merge<T: Copy + Ord>(
    input: &[Interval<T>],
    limits: MergeLimits,
) -> Result<Vec<Interval<T>>, MergeError> {
    let n = input.len();
    if n > limits.max_intervals.min(MAX_INTERVALS) {
        return Err(MergeError::TooManyIntervals);
    }
    let passes = if n <= 1 {
        0
    } else {
        (usize::BITS - (n - 1).leading_zeros()) as usize
    };
    // Precharge all validation, copies, sort passes and compaction before
    // examining the input or allocating. The hard count cap bounds arithmetic.
    let work = n * (5 + 2 * passes);
    if work > limits.max_work.min(MAX_WORK) {
        return Err(MergeError::WorkLimit);
    }
    for (index, interval) in input.iter().enumerate() {
        if interval.start > interval.end {
            return Err(MergeError::ReversedInterval { index });
        }
    }

    let mut sorted = copy(input)?;
    if n > 1 {
        let mut scratch = copy(input)?;
        let mut width = 1;
        while width < n {
            for (run, destination) in sorted.chunks(width * 2).zip(scratch.chunks_mut(width * 2)) {
                let (left, right) = run.split_at(run.len().min(width));
                let (mut l, mut r) = (0, 0);
                // Each pass writes exactly n elements and compares at most n
                // pairs. Unlike a delegated sort, this bound is explicit.
                for slot in destination {
                    if r == right.len() || (l < left.len() && left[l] <= right[r]) {
                        *slot = left[l];
                        l += 1;
                    } else {
                        *slot = right[r];
                        r += 1;
                    }
                }
            }
            std::mem::swap(&mut sorted, &mut scratch);
            width *= 2;
        }
    }

    // The write index never overtakes the read index. Compact in place and
    // coalesce touching intervals since their half-open union has no gap.
    let mut write = 0;
    for read in 0..n {
        let next = sorted[read];
        if next.start == next.end {
            continue;
        }
        if write > 0 && next.start <= sorted[write - 1].end {
            sorted[write - 1].end = sorted[write - 1].end.max(next.end);
        } else {
            sorted[write] = next;
            write += 1;
        }
    }
    sorted.truncate(write);
    Ok(sorted)
}

fn copy<T: Copy>(input: &[T]) -> Result<Vec<T>, MergeError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(input.len())
        .map_err(|_| MergeError::AllocationFailed)?;
    output.extend_from_slice(input);
    Ok(output)
}
