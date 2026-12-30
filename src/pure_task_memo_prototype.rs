#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskKey {
    pub task_id: u32,
    pub arg: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskSpec {
    pub task_id: u32,
    pub pure: bool,
    pub step_cost: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskError {
    BudgetExhausted,
    NegativeInput,
    ArithmeticOverflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    remaining_steps: usize,
}

impl Budget {
    pub fn new(max_steps: usize) -> Self {
        Self {
            remaining_steps: max_steps,
        }
    }

    pub fn remaining(&self) -> usize {
        self.remaining_steps
    }

    pub fn charge(&mut self, steps: usize) -> Result<(), TaskError> {
        if steps > self.remaining_steps {
            return Err(TaskError::BudgetExhausted);
        }
        self.remaining_steps -= steps;
        Ok(())
    }
}

fn compute_value(spec: TaskSpec, arg: i64) -> Result<i64, TaskError> {
    arg.checked_mul(arg)
        .and_then(|sq| sq.checked_add(i64::from(spec.task_id)))
        .ok_or(TaskError::ArithmeticOverflow)
}

pub fn eval_no_cache(spec: TaskSpec, arg: i64, budget: &mut Budget) -> Result<i64, TaskError> {
    if arg < 0 {
        return Err(TaskError::NegativeInput);
    }
    budget.charge(spec.step_cost)?;
    compute_value(spec, arg)
}

#[derive(Debug)]
pub struct BoundedMemo {
    enabled: bool,
    max_entries: usize,
    entries: Vec<(TaskKey, i64)>,
    hits: usize,
    misses: usize,
}

impl BoundedMemo {
    pub fn disabled() -> Self {
        Self::new(false, 0)
    }

    pub fn new(enabled: bool, max_entries: usize) -> Self {
        Self {
            enabled,
            max_entries,
            entries: Vec::new(),
            hits: 0,
            misses: 0,
        }
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    pub fn misses(&self) -> usize {
        self.misses
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn eval(
        &mut self,
        spec: TaskSpec,
        arg: i64,
        budget: &mut Budget,
    ) -> Result<i64, TaskError> {
        if !self.enabled || !spec.pure || self.max_entries == 0 {
            return eval_no_cache(spec, arg, budget);
        }
        if arg < 0 {
            return Err(TaskError::NegativeInput);
        }
        budget.charge(spec.step_cost)?;

        let key = TaskKey {
            task_id: spec.task_id,
            arg,
        };
        if let Some((_, val)) = self.entries.iter().find(|(k, _)| *k == key) {
            self.hits += 1;
            return Ok(*val);
        }

        let val = compute_value(spec, arg)?;
        self.misses += 1;
        if self.entries.len() == self.max_entries {
            self.entries.remove(0);
        }
        self.entries.push((key, val));
        Ok(val)
    }
}
