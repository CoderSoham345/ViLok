#![forbid(unsafe_code)]

#[path = "../src/conv2d_prototype.rs"]
mod conv2d_prototype;

use conv2d_prototype::{ConvError, ConvLimits, KernelMode, Matrix, PaddingMode, conv2d};

#[test]
fn asymmetric_kernel_distinguishes_cross_correlation_and_convolution() {
    let input = Matrix::from_rows(&[vec![1, 2, 3], vec![4, 5, 6], vec![7, 8, 9]]).unwrap();
    let kernel = Matrix::from_rows(&[vec![1, 2], vec![3, 4]]).unwrap();

    // Independent hand calculation:
    // Cross-correlation at (0,0): 1*1 + 2*2 + 4*3 + 5*4 = 1 + 4 + 12 + 20 = 37
    // Convolution (flipped [[4,3],[2,1]]) at (0,0): 1*4 + 2*3 + 4*2 + 5*1 = 4 + 6 + 8 + 5 = 23
    let xcorr = conv2d(
        &input,
        &kernel,
        KernelMode::CrossCorrelation,
        PaddingMode::Valid,
        &ConvLimits::default(),
    )
    .unwrap();
    assert_eq!(xcorr.rows(), 2);
    assert_eq!(xcorr.cols(), 2);
    assert_eq!(xcorr.as_slice(), &[37, 47, 67, 77]);

    let conv = conv2d(
        &input,
        &kernel,
        KernelMode::Convolution,
        PaddingMode::Valid,
        &ConvLimits::default(),
    )
    .unwrap();
    assert_eq!(conv.as_slice(), &[23, 33, 53, 63]);
}

#[test]
fn supports_one_by_one_and_rectangular_inputs_with_zero_padding() {
    let one = Matrix::from_rows(&[vec![7]]).unwrap();
    let k_one = Matrix::from_rows(&[vec![-3]]).unwrap();
    let res_one = conv2d(
        &one,
        &k_one,
        KernelMode::Convolution,
        PaddingMode::Valid,
        &ConvLimits::default(),
    )
    .unwrap();
    assert_eq!(res_one.as_slice(), &[-21]);

    // Rectangular 2x3 input with 1x2 kernel and zero padding (rows=0, cols=1) -> 2x4 output.
    let rect = Matrix::from_rows(&[vec![1, 2, 3], vec![4, 5, 6]]).unwrap();
    let k_rect = Matrix::from_rows(&[vec![1, 10]]).unwrap();
    let padded = conv2d(
        &rect,
        &k_rect,
        KernelMode::CrossCorrelation,
        PaddingMode::Zero { rows: 0, cols: 1 },
        &ConvLimits::default(),
    )
    .unwrap();
    assert_eq!(padded.rows(), 2);
    assert_eq!(padded.cols(), 4);
    assert_eq!(padded.as_slice(), &[10, 21, 32, 3, 40, 54, 65, 6]);
}

#[test]
fn rejects_empty_ragged_and_mismatched_shapes() {
    assert_eq!(
        Matrix::from_rows(&[]),
        Err(ConvError::EmptyMatrix("matrix has zero rows"))
    );
    assert_eq!(
        Matrix::from_rows(&[vec![]]),
        Err(ConvError::EmptyMatrix("matrix has zero columns"))
    );
    assert_eq!(
        Matrix::from_rows(&[vec![1, 2], vec![3]]),
        Err(ConvError::RaggedMatrix {
            row: 1,
            expected: 2,
            found: 1,
        })
    );

    let small = Matrix::from_rows(&[vec![1, 2]]).unwrap();
    let large = Matrix::from_rows(&[vec![1, 2, 3]]).unwrap();
    assert_eq!(
        conv2d(
            &small,
            &large,
            KernelMode::CrossCorrelation,
            PaddingMode::Valid,
            &ConvLimits::default(),
        ),
        Err(ConvError::KernelLargerThanInput {
            input_rows: 1,
            input_cols: 2,
            kernel_rows: 1,
            kernel_cols: 3,
        })
    );
}

#[test]
fn enforces_overflow_preallocation_and_work_limits() {
    let a = Matrix::from_rows(&[vec![i64::MAX]]).unwrap();
    let b = Matrix::from_rows(&[vec![2]]).unwrap();
    assert_eq!(
        conv2d(
            &a,
            &b,
            KernelMode::CrossCorrelation,
            PaddingMode::Valid,
            &ConvLimits::default(),
        ),
        Err(ConvError::ArithmeticOverflow {
            out_row: 0,
            out_col: 0,
        })
    );

    let input = Matrix::from_rows(&[vec![1, 2, 3], vec![4, 5, 6]]).unwrap();
    let kernel = Matrix::from_rows(&[vec![1, 1], vec![1, 1]]).unwrap();

    assert_eq!(
        conv2d(
            &input,
            &kernel,
            KernelMode::CrossCorrelation,
            PaddingMode::Zero { rows: 100, cols: 0 },
            &ConvLimits {
                max_dim: 16,
                ..ConvLimits::default()
            },
        ),
        Err(ConvError::DimensionLimitExceeded { max_dim: 16 })
    );

    assert_eq!(
        conv2d(
            &input,
            &kernel,
            KernelMode::CrossCorrelation,
            PaddingMode::Valid,
            &ConvLimits {
                max_output_elements: 1,
                ..ConvLimits::default()
            },
        ),
        Err(ConvError::OutputLimitExceeded {
            output_elements: 2,
            max_output_elements: 1,
        })
    );

    assert_eq!(
        conv2d(
            &input,
            &kernel,
            KernelMode::CrossCorrelation,
            PaddingMode::Valid,
            &ConvLimits {
                max_mac_ops: 4,
                ..ConvLimits::default()
            },
        ),
        Err(ConvError::WorkLimitExceeded {
            mac_ops: 8,
            max_mac_ops: 4,
        })
    );
}
