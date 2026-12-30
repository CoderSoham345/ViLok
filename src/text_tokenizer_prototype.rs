#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Word,
    Number,
    Punctuation,
    Whitespace,
}

/// One-based inclusive Unicode scalar (`char`) span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScalarSpan {
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: ScalarSpan,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenizerBudget {
    pub max_scalars: usize,
    pub max_tokens: usize,
}

impl Default for TokenizerBudget {
    fn default() -> Self {
        Self {
            max_scalars: 4096,
            max_tokens: 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenizerError {
    ScalarBudgetExceeded { limit: usize },
    TokenBudgetExceeded { limit: usize },
}

fn classify(ch: char) -> TokenKind {
    if ch.is_whitespace() {
        TokenKind::Whitespace
    } else if ch.is_alphabetic() {
        TokenKind::Word
    } else if ch.is_numeric() {
        TokenKind::Number
    } else {
        TokenKind::Punctuation
    }
}

/// Pure, deterministic tokenizer returning tokens with one-based inclusive
/// Unicode scalar spans. Fails atomically when `budget` is exceeded.
pub fn tokenize(input: &str, budget: TokenizerBudget) -> Result<Vec<Token>, TokenizerError> {
    let mut tokens: Vec<Token> = Vec::new();
    let mut scalar_idx: usize = 0;

    let mut current_kind: Option<TokenKind> = None;
    let mut current_start: usize = 0;
    let mut current_text = String::new();

    for ch in input.chars() {
        scalar_idx = scalar_idx
            .checked_add(1)
            .ok_or(TokenizerError::ScalarBudgetExceeded {
                limit: budget.max_scalars,
            })?;
        if scalar_idx > budget.max_scalars {
            return Err(TokenizerError::ScalarBudgetExceeded {
                limit: budget.max_scalars,
            });
        }

        let kind = classify(ch);
        match current_kind {
            Some(prev) if prev == kind => {
                current_text.push(ch);
            }
            Some(prev) => {
                if tokens.len() >= budget.max_tokens {
                    return Err(TokenizerError::TokenBudgetExceeded {
                        limit: budget.max_tokens,
                    });
                }
                tokens.push(Token {
                    kind: prev,
                    span: ScalarSpan {
                        start: current_start,
                        end: scalar_idx - 1,
                    },
                    text: std::mem::take(&mut current_text),
                });
                current_kind = Some(kind);
                current_start = scalar_idx;
                current_text.push(ch);
            }
            None => {
                current_kind = Some(kind);
                current_start = scalar_idx;
                current_text.push(ch);
            }
        }
    }

    if let Some(prev) = current_kind {
        if tokens.len() >= budget.max_tokens {
            return Err(TokenizerError::TokenBudgetExceeded {
                limit: budget.max_tokens,
            });
        }
        tokens.push(Token {
            kind: prev,
            span: ScalarSpan {
                start: current_start,
                end: scalar_idx,
            },
            text: current_text,
        });
    }

    Ok(tokens)
}
