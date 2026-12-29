#![forbid(unsafe_code)]

#[path = "../src/compact_ir_prototype.rs"]
mod compact_ir_prototype;

use compact_ir_prototype::{
    IrErrorKind, IrLimits, IrProgram, IrValue, Opcode, execute_ir, reject_non_pure,
};

fn lim() -> IrLimits {
    IrLimits {
        max_instructions: 64,
        max_constants: 32,
        max_locals: 8,
        max_stack_depth: 16,
        max_steps: 256,
    }
}

#[test]
fn arithmetic_and_bounded_loop_match_reference_value() {
    let prog = IrProgram::new(
        vec![IrValue::Int(0), IrValue::Int(1), IrValue::Int(5)],
        2,
        vec![
            Opcode::PushConst(0),
            Opcode::StoreLocal(0),
            Opcode::PushConst(1),
            Opcode::StoreLocal(1),
            Opcode::LoadLocal(1),
            Opcode::PushConst(2),
            Opcode::Lt,
            Opcode::JumpIfFalse(17),
            Opcode::LoadLocal(0),
            Opcode::LoadLocal(1),
            Opcode::Add,
            Opcode::StoreLocal(0),
            Opcode::LoadLocal(1),
            Opcode::PushConst(1),
            Opcode::Add,
            Opcode::StoreLocal(1),
            Opcode::Jump(4),
            Opcode::LoadLocal(0),
            Opcode::Halt,
        ],
        lim(),
    )
    .unwrap();
    assert_eq!(prog.constants().len(), 3);
    assert_eq!(prog.local_count(), 2);
    assert_eq!(prog.code().len(), 19);
    assert_eq!(execute_ir(&prog, lim()).unwrap(), Some(IrValue::Int(10)));
}

#[test]
fn rejects_non_pure_ops_and_matches_error_kinds() {
    let e = reject_non_pure("read_file").unwrap_err();
    assert_eq!(e.kind, IrErrorKind::UnsupportedOp);
    assert!(!e.is_uncatchable());
    let div0 = IrProgram::new(
        vec![IrValue::Int(10), IrValue::Int(0)],
        0,
        vec![
            Opcode::PushConst(0),
            Opcode::PushConst(1),
            Opcode::Div,
            Opcode::Halt,
        ],
        lim(),
    )
    .unwrap();
    assert_eq!(
        execute_ir(&div0, lim()).unwrap_err().kind,
        IrErrorKind::DivisionByZero
    );
    let ov = IrProgram::new(
        vec![IrValue::Int(i128::MAX), IrValue::Int(1)],
        0,
        vec![
            Opcode::PushConst(0),
            Opcode::PushConst(1),
            Opcode::Add,
            Opcode::Halt,
        ],
        lim(),
    )
    .unwrap();
    let oe = execute_ir(&ov, lim()).unwrap_err();
    assert_eq!(oe.kind, IrErrorKind::ArithmeticOverflow);
    assert!(oe.is_uncatchable());
}

#[test]
fn enforces_compile_stack_and_step_limits_atomically() {
    let too_many_inst = IrProgram::new(
        vec![],
        0,
        vec![Opcode::Halt, Opcode::Halt],
        IrLimits {
            max_instructions: 1,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(too_many_inst.kind, IrErrorKind::InstructionLimitExceeded);
    assert!(too_many_inst.is_uncatchable());
    let stack_prog = IrProgram::new(
        vec![IrValue::Int(1)],
        0,
        vec![Opcode::PushConst(0), Opcode::PushConst(0), Opcode::Halt],
        lim(),
    )
    .unwrap();
    let se = execute_ir(
        &stack_prog,
        IrLimits {
            max_stack_depth: 1,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(se.kind, IrErrorKind::StackLimitExceeded);
    assert!(se.is_uncatchable());
    let inf = IrProgram::new(vec![], 0, vec![Opcode::Jump(0)], lim()).unwrap();
    let le = execute_ir(
        &inf,
        IrLimits {
            max_steps: 5,
            ..lim()
        },
    )
    .unwrap_err();
    assert_eq!(le.kind, IrErrorKind::StepLimitExceeded);
    assert!(le.is_uncatchable());
}

#[test]
fn sub_mul_and_eq_match_reference_value() {
    let prog = IrProgram::new(
        vec![
            IrValue::Int(10),
            IrValue::Int(3),
            IrValue::Int(2),
            IrValue::Int(14),
        ],
        0,
        vec![
            Opcode::PushConst(0),
            Opcode::PushConst(1),
            Opcode::Sub,
            Opcode::PushConst(2),
            Opcode::Mul,
            Opcode::PushConst(3),
            Opcode::Eq,
            Opcode::Halt,
        ],
        lim(),
    )
    .unwrap();
    assert_eq!(execute_ir(&prog, lim()).unwrap(), Some(IrValue::Bool(true)));
}
