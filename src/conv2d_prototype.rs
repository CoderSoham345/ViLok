#![forbid(unsafe_code)]

pub const DEFAULT_MAX_DIM: usize = 256;
pub const DEFAULT_MAX_OUTPUT_ELEMENTS: usize = 4096;
pub const DEFAULT_MAX_MAC_OPS: usize = 65_536;

/// Kernel orientation mode for 2D filtering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelMode {
    /// Applies the kernel directly without flipping.
    CrossCorrelation,
    /// Rotates the kernel 180 degrees (flips both rows and columns) before applying.
    Convolution,
}

/// Padding mode applied to the input matrix before sliding the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaddingMode {
    /// No padding; kernel must fit entirely within the input bounds.
    Valid,
    /// Symmetric zero-padding with explicit nonnegative row and column counts.
    Zero { rows: usize, cols: usize },
}

/// Hard bounds to prevent oversized preallocations and unbounded multiply-accumulate work.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConvLimits {
    pub max_dim: usize,
    pub max_output_elements: usize,
    pub max_mac_ops: usize,
}

impl Default for ConvLimits {
    fn default() -> Self {
        Self {
            max_dim: DEFAULT_MAX_DIM,
            max_output_elements: DEFAULT_MAX_OUTPUT_ELEMENTS,
            max_mac_ops: DEFAULT_MAX_MAC_OPS,
        }
    }
}

/// Immutable rectangular matrix of exact `i64` values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matrix {
    rows: usize,
    cols: usize,
    data: Vec<i64>,
}

impl Matrix {
    /// Validates non-empty rectangular shape and constructs a `Matrix`.
    pub fn from_rows(rows_data: &[Vec<i64>]) -> Result<Self, ConvError> {
        let rows = rows_data.len();
        if rows == 0 {
            return Err(ConvError::EmptyMatrix("matrix has zero rows"));
        }
        let cols = rows_data[0].len();
        if cols == 0 {
            return Err(ConvError::EmptyMatrix("matrix has zero columns"));
        }
        let total = rows.checked_mul(cols).ok_or(ConvError::DimensionOverflow)?;
        let mut data = Vec::with_capacity(total);
        for (r, row) in rows_data.iter().enumerate() {
            if row.len() != cols {
                return Err(ConvError::RaggedMatrix {
                    row: r,
                    expected: cols,
                    found: row.len(),
                });
            }
            data.extend_from_slice(row);
        }
        Ok(Self { rows, cols, data })
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn get(&self, row: usize, col: usize) -> Option<i64> {
        if row < self.rows && col < self.cols {
            self.data.get(row * self.cols + col).copied()
        } else {
            None
        }
    }

    pub fn as_slice(&self) -> &[i64] {
        &self.data
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConvError {
    EmptyMatrix(&'static str),
    RaggedMatrix {
        row: usize,
        expected: usize,
        found: usize,
    },
    DimensionOverflow,
    DimensionLimitExceeded {
        max_dim: usize,
    },
    KernelLargerThanInput {
        input_rows: usize,
        input_cols: usize,
        kernel_rows: usize,
        kernel_cols: usize,
    },
    OutputLimitExceeded {
        output_elements: usize,
        max_output_elements: usize,
    },
    WorkLimitExceeded {
        mac_ops: usize,
        max_mac_ops: usize,
    },
    ArithmeticOverflow {
        out_row: usize,
        out_col: usize,
    },
}

/// Computes checked 2D cross-correlation or convolution using exact `i64` arithmetic.
pub fn conv2d(
    input: &Matrix,
    kernel: &Matrix,
    mode: KernelMode,
    padding: PaddingMode,
    limits: &ConvLimits,
) -> Result<Matrix, ConvError> {
    let (pad_r, pad_c) = match padding {
        PaddingMode::Valid => (0, 0),
        PaddingMode::Zero { rows, cols } => (rows, cols),
    };

    let padded_r = pad_r
        .checked_mul(2)
        .and_then(|p| input.rows.checked_add(p))
        .ok_or(ConvError::DimensionOverflow)?;
    let padded_c = pad_c
        .checked_mul(2)
        .and_then(|p| input.cols.checked_add(p))
        .ok_or(ConvError::DimensionOverflow)?;

    if padded_r > limits.max_dim
        || padded_c > limits.max_dim
        || kernel.rows > limits.max_dim
        || kernel.cols > limits.max_dim
    {
        return Err(ConvError::DimensionLimitExceeded {
            max_dim: limits.max_dim,
        });
    }

    if kernel.rows > padded_r || kernel.cols > padded_c {
        return Err(ConvError::KernelLargerThanInput {
            input_rows: padded_r,
            input_cols: padded_c,
            kernel_rows: kernel.rows,
            kernel_cols: kernel.cols,
        });
    }

    let out_rows = padded_r - kernel.rows + 1;
    let out_cols = padded_c - kernel.cols + 1;
    let output_elements = out_rows
        .checked_mul(out_cols)
        .ok_or(ConvError::DimensionOverflow)?;
    if output_elements > limits.max_output_elements {
        return Err(ConvError::OutputLimitExceeded {
            output_elements,
            max_output_elements: limits.max_output_elements,
        });
    }

    let kernel_elements = kernel
        .rows
        .checked_mul(kernel.cols)
        .ok_or(ConvError::DimensionOverflow)?;
    let mac_ops = output_elements
        .checked_mul(kernel_elements)
        .ok_or(ConvError::DimensionOverflow)?;
    if mac_ops > limits.max_mac_ops {
        return Err(ConvError::WorkLimitExceeded {
            mac_ops,
            max_mac_ops: limits.max_mac_ops,
        });
    }

    let mut data = Vec::with_capacity(output_elements);
    for r in 0..out_rows {
        for c in 0..out_cols {
            let mut acc: i64 = 0;
            for kr in 0..kernel.rows {
                for kc in 0..kernel.cols {
                    let (src_kr, src_kc) = match mode {
                        KernelMode::CrossCorrelation => (kr, kc),
                        KernelMode::Convolution => (kernel.rows - 1 - kr, kernel.cols - 1 - kc),
                    };
                    let kval = kernel.data[src_kr * kernel.cols + src_kc];
                    let in_r_signed = r + kr;
                    let in_c_signed = c + kc;
                    let ival = if in_r_signed >= pad_r && in_c_signed >= pad_c {
                        let ir = in_r_signed - pad_r;
                        let ic = in_c_signed - pad_c;
                        input.get(ir, ic).unwrap_or(0)
                    } else {
                        0
                    };
                    let prod = ival
                        .checked_mul(kval)
                        .ok_or(ConvError::ArithmeticOverflow {
                            out_row: r,
                            out_col: c,
                        })?;
                    acc = acc.checked_add(prod).ok_or(ConvError::ArithmeticOverflow {
                        out_row: r,
                        out_col: c,
                    })?;
                }
            }
            data.push(acc);
        }
    }

    Ok(Matrix {
        rows: out_rows,
        cols: out_cols,
        data,
    })
}
