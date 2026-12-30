// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! The parts of a formula that is being typed, for an editor that shows its
//! functions and references as tokens (NFOR-05).

use std::ops::Range;

use crate::parse::{Expr, Parser, Token, tokenize};

/// What a part of a typed formula is.
#[derive(Clone, Debug, PartialEq)]
pub enum PieceKind {
    /// The name of a function, in capitals, with the parenthesis after it.
    Function(String),
    /// What names cells: a cell, a range, a header, whole rows or columns,
    /// or those of another table.
    Reference(Expr),
    /// An operator, by the ASCII signs that write it.
    Operator(&'static str),
    /// The parenthesis that ends the arguments of a function, or the one of a
    /// group.
    Close,
    /// Anything else: a value, a comma or an opening parenthesis.
    Other,
}

/// A part of a typed formula.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// Where it is in the text, in bytes, without the spaces around it.
    pub range: Range<usize>,
    /// What it is.
    pub kind: PieceKind,
}

/// The parts of a formula, with or without the `=` it starts with. The
/// formula may be unfinished: what cannot be read, as a text with no quote at
/// its end, and all that follows it have no parts.
pub fn pieces(text: &str) -> Vec<Piece> {
    let start = text.len() - text.trim_start().len();
    let start = start + usize::from(text[start..].starts_with('='));
    let mut body = &text[start..];
    let tokens = tokenize(body).or_else(|error| {
        body = body.get(..error.at).unwrap_or_default();
        tokenize(body)
    });
    let tokens = tokens.unwrap_or_default();
    // Where the token before one ends.
    let end_before = |at: usize| {
        let next = tokens.get(at).map_or(body.len(), |token| token.0);
        body.get(..next)
            .map_or(next, |before| before.trim_end().len())
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some((from, token)) = tokens.get(at) {
        let opens = matches!(tokens.get(at + 1), Some((_, Token::Open)));
        let (kind, next) = match token {
            Token::Name(name) if opens => (PieceKind::Function(name.to_uppercase()), at + 2),
            Token::Table(_) | Token::Name(_) | Token::Quoted(_) | Token::Number(_) => {
                reference(body, &tokens, at).unwrap_or((PieceKind::Other, at + 1))
            }
            Token::Op(op) => (PieceKind::Operator(op), at + 1),
            Token::Close => (PieceKind::Close, at + 1),
            _ => (PieceKind::Other, at + 1),
        };
        out.push(Piece {
            range: start + from..start + end_before(next),
            kind,
        });
        at = next;
    }
    out
}

/// The reference that starts at a token, as long as it goes, and the token
/// after it.
fn reference(text: &str, tokens: &[(usize, Token)], at: usize) -> Option<(PieceKind, usize)> {
    let read = |all: bool| {
        let mut parser = Parser {
            text,
            tokens,
            pos: at,
            depth: 0,
            deepest: 0,
            names: Vec::new(),
        };
        let part = if all {
            parser.reference()
        } else {
            parser.primary()
        };
        let part = part.ok().filter(|part| {
            matches!(
                part,
                Expr::Cell(_)
                    | Expr::Range(..)
                    | Expr::Header(_)
                    | Expr::Lines(..)
                    | Expr::Of(..)
                    | Expr::Spilled(_)
            )
        });
        Some((PieceKind::Reference(part?), parser.pos))
    };
    read(true).or_else(|| read(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts of a text: functions with their parenthesis, references
    /// between brackets, and the others as they are.
    fn shown(text: &str) -> String {
        let show = |piece: Piece| {
            let part = &text[piece.range];
            match piece.kind {
                PieceKind::Function(name) => format!("{name}<"),
                PieceKind::Reference(_) => format!("[{part}]"),
                PieceKind::Close => ">".to_owned(),
                PieceKind::Operator(op) => op.to_owned(),
                PieceKind::Other => part.to_owned(),
            }
        };
        let all: Vec<String> = pieces(text).into_iter().map(show).collect();
        all.join(" ")
    }

    /// T103 (T103-formula-editor AC-7): functions and references are the
    /// tokens of a formula, whatever is still missing in it.
    #[test]
    fn t103_the_parts_of_a_formula() {
        for (text, parts) in [
            (
                "=sum(B2:E2)×2006 Revenue",
                "SUM< [B2:E2] > * [2006 Revenue]",
            ),
            (
                "=SUM(Table 2::B2 : B9, C)",
                "SUM< [Table 2::B2 : B9] , [C] >",
            ),
            ("= 'Net price' ≥ 2:6", "[Net price] >= [2:6]"),
            ("=S 2::T::$A$1-A1#", "[S 2::T::$A$1] - [A1#]"),
            // Unfinished.
            ("", ""),
            ("=", ""),
            ("=IF(A1,", "IF< [A1] ,"),
            ("=A1+\"a, B2", "[A1] +"),
            ("=B2:", "[B2] :"),
            ("=A1:INDEX(B1", "[A1] : INDEX< [B1]"),
            ("=1.5%+(TRUE", "1.5 % + ( TRUE"),
        ] {
            let parts = parts.replace("[Net price]", "['Net price']");
            assert_eq!(shown(text), parts, "{text}");
        }
    }
}
