#![forbid(unsafe_code)]

#[path = "../src/text_tokenizer_prototype.rs"]
mod text_tokenizer_prototype;

use text_tokenizer_prototype::{
    ScalarSpan, Token, TokenKind, TokenizerBudget, TokenizerError, tokenize,
};

#[test]
fn empty_input_returns_empty_token_list() {
    let tokens = tokenize("", TokenizerBudget::default()).unwrap();
    assert!(tokens.is_empty());
}

#[test]
fn classifies_words_numbers_punctuation_and_whitespace_with_one_based_spans() {
    let tokens = tokenize("Hi 42!", TokenizerBudget::default()).unwrap();
    assert_eq!(
        tokens,
        vec![
            Token {
                kind: TokenKind::Word,
                span: ScalarSpan { start: 1, end: 2 },
                text: "Hi".to_string(),
            },
            Token {
                kind: TokenKind::Whitespace,
                span: ScalarSpan { start: 3, end: 3 },
                text: " ".to_string(),
            },
            Token {
                kind: TokenKind::Number,
                span: ScalarSpan { start: 4, end: 5 },
                text: "42".to_string(),
            },
            Token {
                kind: TokenKind::Punctuation,
                span: ScalarSpan { start: 6, end: 6 },
                text: "!".to_string(),
            },
        ]
    );
}

#[test]
fn tracks_unicode_scalar_spans_across_multibyte_chars() {
    // "क १!" -> 'क' (1), ' ' (2), '१' (3), '!' (4)
    let tokens = tokenize("क १!", TokenizerBudget::default()).unwrap();
    assert_eq!(
        tokens,
        vec![
            Token {
                kind: TokenKind::Word,
                span: ScalarSpan { start: 1, end: 1 },
                text: "क".to_string(),
            },
            Token {
                kind: TokenKind::Whitespace,
                span: ScalarSpan { start: 2, end: 2 },
                text: " ".to_string(),
            },
            Token {
                kind: TokenKind::Number,
                span: ScalarSpan { start: 3, end: 3 },
                text: "१".to_string(),
            },
            Token {
                kind: TokenKind::Punctuation,
                span: ScalarSpan { start: 4, end: 4 },
                text: "!".to_string(),
            },
        ]
    );
}

#[test]
fn enforces_scalar_and_token_budgets_atomically() {
    let scalar_err = tokenize(
        "abcdef",
        TokenizerBudget {
            max_scalars: 4,
            max_tokens: 10,
        },
    );
    assert_eq!(
        scalar_err,
        Err(TokenizerError::ScalarBudgetExceeded { limit: 4 })
    );

    let token_err = tokenize(
        "a 1 !",
        TokenizerBudget {
            max_scalars: 20,
            max_tokens: 3,
        },
    );
    assert_eq!(
        token_err,
        Err(TokenizerError::TokenBudgetExceeded { limit: 3 })
    );
}

#[test]
fn decomposed_combining_mark_preserves_scalar_spans_and_exact_reconstruction() {
    let input = "e\u{0301}";
    let tokens = tokenize(input, TokenizerBudget::default()).unwrap();
    assert_eq!(
        tokens,
        vec![
            Token {
                kind: TokenKind::Word,
                span: ScalarSpan { start: 1, end: 1 },
                text: "e".to_string(),
            },
            Token {
                kind: TokenKind::Punctuation,
                span: ScalarSpan { start: 2, end: 2 },
                text: "\u{0301}".to_string(),
            },
        ]
    );
    let reconstructed: String = tokens.iter().map(|t| t.text.as_str()).collect();
    assert_eq!(reconstructed, input);
}
