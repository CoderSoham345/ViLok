//! Proposal only: portable, bounded layout over the existing typed window model.
use crate::window_prototype::{Action, Id, Kind, MAX_CONTROLS, Spec, Window};

const CALCULATOR_SOURCE: &str = include_str!("../examples/calculator-app.vilok");
const UNIT_CONVERTER_SOURCE: &str = include_str!("../examples/unit-converter-app.vilok");

pub const MAX_EXTENT: u16 = 8192;
pub const DEFAULT_GAP: u16 = 12;
pub const CONTROL_HEIGHT: u16 = 56;

#[derive(Debug, PartialEq, Eq)]
pub enum LayoutError {
    Window(crate::window_prototype::Error),
    EmptyRow,
    InvalidExtent,
    TooSmall,
    ControlOrder,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}
pub struct Cell {
    pub id: Id,
    pub rect: Rect,
}
pub struct Frame {
    pub cells: Vec<Cell>,
    pub height: u16,
}

/// Layout is a vertical stack of rows. Require declaration order so visual,
/// keyboard and assistive-technology navigation cannot accidentally diverge.
pub struct Scene<'a> {
    pub window: Window,
    specs: &'a [Spec],
    rows: &'a [&'a [Id]],
    gap: u16,
}

impl<'a> Scene<'a> {
    pub fn new(specs: &'a [Spec], rows: &'a [&'a [Id]], gap: u16) -> Result<Self, LayoutError> {
        if gap > 64 || rows.len() > MAX_CONTROLS || specs.is_empty() {
            return Err(LayoutError::InvalidExtent);
        }
        let window = Window::new(specs).map_err(LayoutError::Window)?;
        let mut index = 0;
        for row in rows {
            if row.is_empty() {
                return Err(LayoutError::EmptyRow);
            }
            if row.len() > specs.len() - index {
                return Err(LayoutError::ControlOrder);
            }
            for id in *row {
                if specs[index].id != *id {
                    return Err(LayoutError::ControlOrder);
                }
                index += 1;
            }
        }
        if index != specs.len() {
            return Err(LayoutError::ControlOrder);
        }
        Ok(Self {
            window,
            specs,
            rows,
            gap,
        })
    }
    pub fn gap(&self) -> u16 {
        self.gap
    }
    pub fn specs(&self) -> &[Spec] {
        self.specs
    }
    /// Whole-pixel logical coordinates. Overflowing rows wrap in source order;
    /// earlier equal-width cells get the deterministic one-pixel remainder.
    pub fn frame(&self, width: u16) -> Result<Frame, LayoutError> {
        if width == 0 || width > MAX_EXTENT {
            return Err(LayoutError::InvalidExtent);
        }
        let mut cells = Vec::with_capacity(self.specs.len());
        let mut y = 0;
        let mut i = 0;
        for group in self.rows {
            let mut left = *group;
            while !left.is_empty() {
                let mut min = 0;
                let mut n = 0;
                for spec in &self.specs[i..i + left.len()] {
                    let minimum = match spec.kind {
                        Kind::NumberBox | Kind::TextBox => 144,
                        Kind::Button(_) => 88,
                        Kind::NumberOutput | Kind::TextOutput => 96,
                    };
                    let next = usize::max(min, minimum);
                    if next * (n + 1) + usize::from(self.gap) * n > usize::from(width) {
                        break;
                    }
                    min = next;
                    n += 1;
                }
                if n == 0 {
                    return Err(LayoutError::TooSmall);
                }
                let count = n as u16;
                let available = width - (count - 1) * self.gap;
                let mut x = 0;
                for (k, id) in left[..n].iter().enumerate() {
                    let w = available / count + u16::from((k as u16) < available % count);
                    cells.push(Cell {
                        id: *id,
                        rect: Rect {
                            x,
                            y,
                            width: w,
                            height: CONTROL_HEIGHT,
                        },
                    });
                    x += w + self.gap;
                }
                y += CONTROL_HEIGHT + self.gap;
                i += n;
                left = &left[n..];
            }
        }
        Ok(Frame {
            cells,
            height: y - self.gap,
        })
    }
}

// Hand-authored descriptors, not ViLok parser commands.
// Calculations execute actual checked ViLok source via the reusable Action::RunVilok bridge.
pub fn calculator() -> Scene<'static> {
    const A: Id = Id(1);
    const B: Id = Id(2);
    const OUT: Id = Id(5);
    static INPUTS: [Id; 2] = [A, B];
    static SPECS: [Spec; 5] = [
        Spec {
            id: A,
            label: "First number",
            kind: Kind::NumberBox,
        },
        Spec {
            id: B,
            label: "Second number",
            kind: Kind::NumberBox,
        },
        Spec {
            id: Id(3),
            label: "Add",
            kind: Kind::Button(Action::RunVilok {
                source: CALCULATOR_SOURCE,
                mode: Some("1"),
                inputs: &INPUTS,
                output: OUT,
            }),
        },
        Spec {
            id: Id(4),
            label: "Subtract",
            kind: Kind::Button(Action::RunVilok {
                source: CALCULATOR_SOURCE,
                mode: Some("2"),
                inputs: &INPUTS,
                output: OUT,
            }),
        },
        Spec {
            id: OUT,
            label: "Result",
            kind: Kind::NumberOutput,
        },
    ];
    Scene::new(&SPECS, &[&[A, B], &[Id(3), Id(4)], &[OUT]], DEFAULT_GAP)
        .expect("valid built-in calculator")
}

/// Second descriptor: the renderer is shared unchanged with the calculator.
pub fn greeter() -> Scene<'static> {
    static SPECS: [Spec; 3] = [
        Spec {
            id: Id(1),
            label: "Name",
            kind: Kind::TextBox,
        },
        Spec {
            id: Id(2),
            label: "Say hello",
            kind: Kind::Button(Action::Greet {
                name: Id(1),
                output: Id(3),
            }),
        },
        Spec {
            id: Id(3),
            label: "Greeting",
            kind: Kind::TextOutput,
        },
    ];
    Scene::new(&SPECS, &[&[Id(1)], &[Id(2)], &[Id(3)]], 8).expect("valid built-in greeter")
}

/// Third descriptor: ViLok unit converter sharing the same layout, renderer,
/// and reusable `Action::RunVilok` execution bridge unchanged with the calculator.
pub fn unit_converter() -> Scene<'static> {
    const INPUT: Id = Id(1);
    const KM_TO_MI: Id = Id(2);
    const MI_TO_KM: Id = Id(3);
    const C_TO_F: Id = Id(4);
    const F_TO_C: Id = Id(5);
    const OUT: Id = Id(6);
    static INPUTS: [Id; 1] = [INPUT];
    static SPECS: [Spec; 6] = [
        Spec {
            id: INPUT,
            label: "Value",
            kind: Kind::NumberBox,
        },
        Spec {
            id: KM_TO_MI,
            label: "km to mi",
            kind: Kind::Button(Action::RunVilok {
                source: UNIT_CONVERTER_SOURCE,
                mode: Some("1"),
                inputs: &INPUTS,
                output: OUT,
            }),
        },
        Spec {
            id: MI_TO_KM,
            label: "mi to km",
            kind: Kind::Button(Action::RunVilok {
                source: UNIT_CONVERTER_SOURCE,
                mode: Some("2"),
                inputs: &INPUTS,
                output: OUT,
            }),
        },
        Spec {
            id: C_TO_F,
            label: "C to F",
            kind: Kind::Button(Action::RunVilok {
                source: UNIT_CONVERTER_SOURCE,
                mode: Some("3"),
                inputs: &INPUTS,
                output: OUT,
            }),
        },
        Spec {
            id: F_TO_C,
            label: "F to C",
            kind: Kind::Button(Action::RunVilok {
                source: UNIT_CONVERTER_SOURCE,
                mode: Some("4"),
                inputs: &INPUTS,
                output: OUT,
            }),
        },
        Spec {
            id: OUT,
            label: "Converted value",
            kind: Kind::NumberOutput,
        },
    ];
    Scene::new(
        &SPECS,
        &[&[INPUT], &[KM_TO_MI, MI_TO_KM], &[C_TO_F, F_TO_C], &[OUT]],
        DEFAULT_GAP,
    )
    .expect("valid built-in unit converter")
}
