use std::fmt;

/// The parser could not finish a parse.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyntaxError {
    /// The lexer could not read a token, or the state has no action for it.
    UnexpectedToken {
        offset: usize,
        state: u16,
        term: Option<u16>,
    },
    /// More than one distinct action matches the lookahead in the strict parser.
    Ambiguous {
        offset: usize,
        state: u16,
        term: u16,
    },
    /// A tokenizer or specializer returned a reserved or out-of-range term.
    InvalidTokenTerm { offset: usize, term: u16 },
    /// An external token has an invalid absolute UTF-16 end offset.
    InvalidTokenEnd { offset: usize, end: usize },
    /// The action needs a stack frame or goto that does not exist.
    InvalidTransition { offset: usize, state: u16 },
    /// The parser or tokenizer exceeded its work or progress limit.
    LimitExceeded { offset: usize },
}

impl SyntaxError {
    pub fn map_offset(mut self, map: impl FnOnce(usize) -> usize) -> Self {
        let offset = match &mut self {
            Self::UnexpectedToken { offset, .. }
            | Self::Ambiguous { offset, .. }
            | Self::InvalidTokenTerm { offset, .. }
            | Self::InvalidTokenEnd { offset, .. }
            | Self::InvalidTransition { offset, .. }
            | Self::LimitExceeded { offset } => offset,
        };
        *offset = map(*offset);
        self
    }
}

impl fmt::Display for SyntaxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedToken {
                offset,
                state,
                term: Some(term),
            } => {
                write!(
                    f,
                    "unexpected Lezer term {term} in state {state} at byte {offset}"
                )
            }
            Self::UnexpectedToken {
                offset,
                state,
                term: None,
            } => {
                write!(f, "no Lezer token in state {state} at byte {offset}")
            }
            Self::Ambiguous {
                offset,
                state,
                term,
            } => {
                write!(
                    f,
                    "ambiguous Lezer actions for term {term} in state {state} at byte {offset}"
                )
            }
            Self::InvalidTokenTerm { offset, term } => {
                write!(f, "invalid Lezer token term {term} at byte {offset}")
            }
            Self::InvalidTokenEnd { offset, end } => {
                write!(
                    f,
                    "invalid Lezer token end at UTF-16 offset {end} for byte {offset}"
                )
            }
            Self::InvalidTransition { offset, state } => {
                write!(
                    f,
                    "invalid Lezer transition in state {state} at byte {offset}"
                )
            }
            Self::LimitExceeded { offset } => {
                write!(f, "Lezer parse limit exceeded at byte {offset}")
            }
        }
    }
}

impl std::error::Error for SyntaxError {}
