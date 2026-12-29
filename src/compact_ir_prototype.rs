#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrValue {
    Int(i128),
    Bool(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrErrorKind {
    UnsupportedOp,
    DivisionByZero,
    TypeMismatch,
    UninitializedLocal,
    InvalidJump,
    StackUnderflow,
    ArithmeticOverflow,
    InstructionLimitExceeded,
    ConstantLimitExceeded,
    LocalLimitExceeded,
    StackLimitExceeded,
    StepLimitExceeded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrError {
    pub kind: IrErrorKind,
    pub message: String,
}

impl IrError {
    fn new(kind: IrErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
    pub fn is_uncatchable(&self) -> bool {
        matches!(
            self.kind,
            IrErrorKind::ArithmeticOverflow
                | IrErrorKind::InstructionLimitExceeded
                | IrErrorKind::ConstantLimitExceeded
                | IrErrorKind::LocalLimitExceeded
                | IrErrorKind::StackLimitExceeded
                | IrErrorKind::StepLimitExceeded
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IrLimits {
    pub max_instructions: usize,
    pub max_constants: usize,
    pub max_locals: usize,
    pub max_stack_depth: usize,
    pub max_steps: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opcode {
    PushConst(usize),
    LoadLocal(usize),
    StoreLocal(usize),
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Eq,
    Jump(usize),
    JumpIfFalse(usize),
    Halt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IrProgram {
    constants: Vec<IrValue>,
    local_count: usize,
    code: Vec<Opcode>,
}

impl IrProgram {
    pub fn new(
        constants: Vec<IrValue>,
        local_count: usize,
        code: Vec<Opcode>,
        limits: IrLimits,
    ) -> Result<Self, IrError> {
        if constants.len() > limits.max_constants {
            return Err(IrError::new(
                IrErrorKind::ConstantLimitExceeded,
                "constant pool exceeds max_constants",
            ));
        }
        if local_count > limits.max_locals {
            return Err(IrError::new(
                IrErrorKind::LocalLimitExceeded,
                "local slot count exceeds max_locals",
            ));
        }
        if code.len() > limits.max_instructions {
            return Err(IrError::new(
                IrErrorKind::InstructionLimitExceeded,
                "instruction count exceeds max_instructions",
            ));
        }
        for op in &code {
            match *op {
                Opcode::Jump(t) | Opcode::JumpIfFalse(t) if t >= code.len() => {
                    return Err(IrError::new(
                        IrErrorKind::InvalidJump,
                        format!("jump target {t} out of bounds"),
                    ));
                }
                Opcode::PushConst(c) if c >= constants.len() => {
                    return Err(IrError::new(
                        IrErrorKind::InvalidJump,
                        format!("constant index {c} out of bounds"),
                    ));
                }
                Opcode::LoadLocal(l) | Opcode::StoreLocal(l) if l >= local_count => {
                    return Err(IrError::new(
                        IrErrorKind::InvalidJump,
                        format!("local index {l} out of bounds"),
                    ));
                }
                _ => {}
            }
        }
        Ok(Self {
            constants,
            local_count,
            code,
        })
    }
    pub fn constants(&self) -> &[IrValue] {
        &self.constants
    }
    pub fn local_count(&self) -> usize {
        self.local_count
    }
    pub fn code(&self) -> &[Opcode] {
        &self.code
    }
}

pub fn reject_non_pure(feature: &str) -> Result<(), IrError> {
    Err(IrError::new(
        IrErrorKind::UnsupportedOp,
        format!("non-pure operation rejected in compact IR subset: {feature}"),
    ))
}

fn pop_int(stack: &mut Vec<IrValue>) -> Result<i128, IrError> {
    match stack
        .pop()
        .ok_or_else(|| IrError::new(IrErrorKind::StackUnderflow, "operand stack underflow"))?
    {
        IrValue::Int(v) => Ok(v),
        IrValue::Bool(_) => Err(IrError::new(
            IrErrorKind::TypeMismatch,
            "expected Int operand",
        )),
    }
}

fn push_val(stack: &mut Vec<IrValue>, v: IrValue, max_depth: usize) -> Result<(), IrError> {
    if stack.len() >= max_depth {
        return Err(IrError::new(
            IrErrorKind::StackLimitExceeded,
            format!("stack depth exceeded max_stack_depth ({max_depth})"),
        ));
    }
    stack.push(v);
    Ok(())
}

pub fn execute_ir(program: &IrProgram, limits: IrLimits) -> Result<Option<IrValue>, IrError> {
    let mut stack = Vec::new();
    stack
        .try_reserve_exact(limits.max_stack_depth)
        .map_err(|_| {
            IrError::new(
                IrErrorKind::StackLimitExceeded,
                "failed to reserve bounded stack",
            )
        })?;
    let mut locals: Vec<Option<IrValue>> = vec![None; program.local_count];
    let mut ip = 0usize;
    let mut steps = 0usize;
    while ip < program.code.len() {
        steps = steps
            .checked_add(1)
            .ok_or_else(|| IrError::new(IrErrorKind::StepLimitExceeded, "step counter overflow"))?;
        if steps > limits.max_steps {
            return Err(IrError::new(
                IrErrorKind::StepLimitExceeded,
                format!("execution exceeded max_steps ({})", limits.max_steps),
            ));
        }
        let op = program.code[ip];
        ip += 1;
        match op {
            Opcode::PushConst(idx) => {
                push_val(&mut stack, program.constants[idx], limits.max_stack_depth)?
            }
            Opcode::LoadLocal(idx) => {
                let v = locals[idx].ok_or_else(|| {
                    IrError::new(
                        IrErrorKind::UninitializedLocal,
                        format!("local slot {idx} is uninitialized"),
                    )
                })?;
                push_val(&mut stack, v, limits.max_stack_depth)?;
            }
            Opcode::StoreLocal(idx) => {
                let v = stack.pop().ok_or_else(|| {
                    IrError::new(IrErrorKind::StackUnderflow, "stack underflow on store")
                })?;
                locals[idx] = Some(v);
            }
            Opcode::Add => {
                let b = pop_int(&mut stack)?;
                let a = pop_int(&mut stack)?;
                let r = a.checked_add(b).ok_or_else(|| {
                    IrError::new(IrErrorKind::ArithmeticOverflow, "integer addition overflow")
                })?;
                push_val(&mut stack, IrValue::Int(r), limits.max_stack_depth)?;
            }
            Opcode::Sub => {
                let b = pop_int(&mut stack)?;
                let a = pop_int(&mut stack)?;
                let r = a.checked_sub(b).ok_or_else(|| {
                    IrError::new(
                        IrErrorKind::ArithmeticOverflow,
                        "integer subtraction overflow",
                    )
                })?;
                push_val(&mut stack, IrValue::Int(r), limits.max_stack_depth)?;
            }
            Opcode::Mul => {
                let b = pop_int(&mut stack)?;
                let a = pop_int(&mut stack)?;
                let r = a.checked_mul(b).ok_or_else(|| {
                    IrError::new(
                        IrErrorKind::ArithmeticOverflow,
                        "integer multiplication overflow",
                    )
                })?;
                push_val(&mut stack, IrValue::Int(r), limits.max_stack_depth)?;
            }
            Opcode::Div => {
                let b = pop_int(&mut stack)?;
                let a = pop_int(&mut stack)?;
                if b == 0 {
                    return Err(IrError::new(
                        IrErrorKind::DivisionByZero,
                        "division by zero",
                    ));
                }
                let r = a.checked_div(b).ok_or_else(|| {
                    IrError::new(IrErrorKind::ArithmeticOverflow, "integer division overflow")
                })?;
                push_val(&mut stack, IrValue::Int(r), limits.max_stack_depth)?;
            }
            Opcode::Lt => {
                let b = pop_int(&mut stack)?;
                let a = pop_int(&mut stack)?;
                push_val(&mut stack, IrValue::Bool(a < b), limits.max_stack_depth)?;
            }
            Opcode::Eq => {
                let b = stack.pop().ok_or_else(|| {
                    IrError::new(IrErrorKind::StackUnderflow, "stack underflow on eq")
                })?;
                let a = stack.pop().ok_or_else(|| {
                    IrError::new(IrErrorKind::StackUnderflow, "stack underflow on eq")
                })?;
                push_val(&mut stack, IrValue::Bool(a == b), limits.max_stack_depth)?;
            }
            Opcode::Jump(t) => {
                ip = t;
            }
            Opcode::JumpIfFalse(t) => {
                match stack.pop().ok_or_else(|| {
                    IrError::new(IrErrorKind::StackUnderflow, "stack underflow on branch")
                })? {
                    IrValue::Bool(false) => {
                        ip = t;
                    }
                    IrValue::Bool(true) => {}
                    IrValue::Int(_) => {
                        return Err(IrError::new(
                            IrErrorKind::TypeMismatch,
                            "expected Bool condition",
                        ));
                    }
                }
            }
            Opcode::Halt => return Ok(stack.pop()),
        }
    }
    Ok(stack.pop())
}
