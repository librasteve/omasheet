// Copyright (c) 2026 Stephen Roe

//! Recursive-descent parser for OMX expressions.
//!
//! Precedence, loosest first:
//! `|>`, `or`, `and`, `not`, `//`, comparison and `in`, `..` and `^n`, `+ -`, `* /`,
//! unary `-`, `**`, then postfix `[ ]`, `.Name` and calls.

use crate::ast::{BinOp, Expr, ExprKind, Lit, UnOp, reads_back};
use crate::decimal::Dec;
use crate::diag::{Diagnostic, Span};
use crate::lexer::{Tok, Token, lex};
use crate::rational::Rat;

type R<T> = Result<T, Diagnostic>;

/// Parse one expression from `text`, which starts at byte `base` of `src`.
pub fn parse_expr(text: &str, src: u32, base: usize) -> R<Expr> {
    let toks = lex(text, src, base)?;
    let mut p = Parser { toks, pos: 0 };
    if p.peek() == &Tok::Eof {
        return Err(Diagnostic::new(p.span(), "expected an expression"));
    }
    let parsed = p.seq().and_then(|e| {
        if p.peek() == &Tok::Eof {
            Ok(e)
        } else {
            Err(p.unexpected("an operator or the end of the expression"))
        }
    });
    parsed.map_err(|d| shift_or_fraction(&p.toks, text, base, d))
}

/// `a+<1/10>` reads as a shift, `+<`, and a `>` with nothing to compare. A
/// `+<` run straight into a number, with a `>` somewhere after it, is most
/// likely a sum with a fraction, so the error says how to write one.
fn shift_or_fraction(toks: &[Token], text: &str, base: usize, d: Diagnostic) -> Diagnostic {
    if d.help.is_some() {
        return d;
    }
    let touching = |t: &Token| {
        let at = (t.span.end as usize).saturating_sub(base);
        t.tok == Tok::PlusLt
            && text
                .as_bytes()
                .get(at)
                .is_some_and(|b| b.is_ascii_digit() || *b == b'-')
    };
    let Some(i) = toks.iter().position(touching) else {
        return d;
    };
    if !toks[i..].iter().any(|t| t.tok == Tok::Gt) {
        return d;
    }
    d.with_help("`+<` is a shift; to add a fraction put a space after the `+`, as in `a + <1/10>`")
}

struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> &Tok {
        &self.toks[self.pos].tok
    }

    fn span(&self) -> Span {
        self.toks[self.pos].span
    }

    fn prev_span(&self) -> Span {
        self.toks[self.pos.saturating_sub(1)].span
    }

    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos].clone();
        if self.pos + 1 < self.toks.len() {
            self.pos += 1;
        }
        t
    }

    fn eat(&mut self, tok: &Tok) -> bool {
        if self.peek() == tok {
            self.bump();
            true
        } else {
            false
        }
    }

    fn unexpected(&self, wanted: &str) -> Diagnostic {
        let d = Diagnostic::new(
            self.span(),
            format!("expected {wanted}, found {}", self.peek().describe()),
        );
        if self.peek() == &Tok::Assign {
            d.with_help("use `==` to compare; `=` is not a comparison")
        } else {
            d
        }
    }

    fn expect(&mut self, tok: Tok, wanted: &str) -> R<()> {
        if self.eat(&tok) {
            Ok(())
        } else {
            Err(self.unexpected(wanted))
        }
    }

    fn ident(&mut self, wanted: &str) -> R<(String, Span)> {
        if let Tok::Ident(name) = self.peek().clone() {
            let span = self.bump().span;
            Ok((name, span))
        } else {
            Err(self.unexpected(wanted))
        }
    }

    /// A sequence, `a, b, rule ... limit`, or a plain expression. Only a
    /// whole formula may be one: inside brackets and arguments a comma
    /// still separates, so `sum(a, b)` and `[a, b]` are untouched.
    fn seq(&mut self) -> R<Expr> {
        let first = self.expr()?;
        if !matches!(self.peek(), Tok::Comma | Tok::DotDotDot) {
            return Ok(first);
        }
        let start = first.span;
        let mut terms = vec![first];
        while self.eat(&Tok::Comma) {
            terms.push(self.expr()?);
        }
        self.expect(Tok::DotDotDot, "`...` after the terms of a sequence")?;
        let limit = self.expr()?;
        // The last term is the rule when it reads a back-reference, and
        // another seed when it does not.
        let rule = terms
            .last()
            .is_some_and(reads_back)
            .then(|| Box::new(terms.pop().unwrap()));
        Ok(Expr {
            kind: ExprKind::Seq {
                seeds: terms,
                rule,
                limit: Box::new(limit),
            },
            span: start.to(self.prev_span()),
        })
    }

    fn expr(&mut self) -> R<Expr> {
        let mut lhs = self.conditional()?;
        while self.eat(&Tok::Pipe) {
            let (name, name_span) = self.ident("a function name after `|>`")?;
            self.expect(Tok::LParen, "`(`")?;
            let start = lhs.span;
            let mut args = vec![lhs];
            args.extend(self.args()?);
            lhs = Expr {
                kind: ExprKind::Call(name, name_span, args),
                span: start.to(self.prev_span()),
            };
        }
        Ok(lhs)
    }

    /// `c ?? a !! b`, Raku's conditional: `if c then a else b`. Looser than
    /// `or`, so the condition is all of what comes before `??`, and it
    /// nests to the right: `a ?? 1 !! b ?? 2 !! 3`.
    fn conditional(&mut self) -> R<Expr> {
        let cond = self.or()?;
        if !self.eat(&Tok::Query) {
            return Ok(cond);
        }
        let then = self.expr()?;
        if !self.eat(&Tok::Bang) {
            let mut err = self.unexpected("`!!`");
            err.help = Some("Raku's conditional is `c ?? a !! b`".into());
            return Err(err);
        }
        let otherwise = self.conditional()?;
        let span = cond.span.to(otherwise.span);
        Ok(Expr {
            kind: ExprKind::If(Box::new(cond), Box::new(then), Box::new(otherwise)),
            span,
        })
    }

    /// Arguments after an already-consumed `(`, through the closing `)`.
    fn args(&mut self) -> R<Vec<Expr>> {
        let mut args = Vec::new();
        if self.eat(&Tok::RParen) {
            return Ok(args);
        }
        loop {
            // `Name := expr`, an argument given a name: what `agg` names
            // the column of an aggregate by.
            if let Tok::Ident(name) = self.peek().clone()
                && self
                    .toks
                    .get(self.pos + 1)
                    .is_some_and(|t| t.tok == Tok::Define)
            {
                let name_span = self.bump().span;
                self.bump();
                let value = self.expr()?;
                let span = name_span.to(value.span);
                args.push(Expr {
                    kind: ExprKind::Named(name, name_span, Box::new(value)),
                    span,
                });
            } else {
                // `cum_sum(Date by Account)`: an order key and its partition.
                // `rank(by Region)` is the partition alone: `by` with no
                // key before it, which `Own` stands in for.
                let alone = matches!(self.peek(), Tok::Ident(w) if w == "by")
                    && matches!(
                        self.toks.get(self.pos + 1).map(|t| &t.tok),
                        Some(Tok::Ident(_))
                    );
                let e = if alone {
                    Expr {
                        kind: ExprKind::Own,
                        span: self.toks[self.pos].span,
                    }
                } else {
                    self.expr()?
                };
                args.push(self.by(e)?);
            }
            if self.eat(&Tok::Comma) {
                continue;
            }
            self.expect(Tok::RParen, "`,` or `)`")?;
            return Ok(args);
        }
    }

    /// A row slot's expression, with the `by Region, Year` after it if one
    /// follows: nothing else can follow an expression in a slot, so the
    /// word is not taken from a name anyone could have meant.
    fn by(&mut self, e: Expr) -> R<Expr> {
        if !matches!(self.peek(), Tok::Ident(w) if w == "by") {
            return Ok(e);
        }
        self.bump();
        let mut keys = vec![self.ident("a column name after `by`")?];
        while self.eat(&Tok::Comma) {
            keys.push(self.ident("a column name after `,`")?);
        }
        let span = e.span.to(self.prev_span());
        Ok(Expr {
            kind: ExprKind::By(Box::new(e), keys),
            span,
        })
    }

    fn binary(lhs: Expr, op: BinOp, rhs: Expr) -> Expr {
        let span = lhs.span.to(rhs.span);
        Expr {
            kind: ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)),
            span,
        }
    }

    /// `xor`, `nand` and `nor` are written between two values and mean the
    /// call of the same name, which the checker writes out in `and`, `or`
    /// and `not`.
    fn gate(name: &str, lhs: Expr, rhs: Expr) -> Expr {
        let span = lhs.span.to(rhs.span);
        Expr {
            kind: ExprKind::Call(name.to_string(), span, vec![lhs, rhs]),
            span,
        }
    }

    /// `or` and `nor`, the loosest of the gates.
    fn or(&mut self) -> R<Expr> {
        let mut lhs = self.xor()?;
        loop {
            if self.eat(&Tok::Or) {
                let rhs = self.xor()?;
                lhs = Self::binary(lhs, BinOp::Or, rhs);
            } else if self.eat(&Tok::Nor) {
                let rhs = self.xor()?;
                lhs = Self::gate("nor", lhs, rhs);
            } else {
                return Ok(lhs);
            }
        }
    }

    fn xor(&mut self) -> R<Expr> {
        let mut lhs = self.and()?;
        while self.eat(&Tok::Xor) {
            let rhs = self.and()?;
            lhs = Self::gate("xor", lhs, rhs);
        }
        Ok(lhs)
    }

    /// `and` and `nand`, the tightest of them.
    fn and(&mut self) -> R<Expr> {
        let mut lhs = self.not()?;
        loop {
            if self.eat(&Tok::And) {
                let rhs = self.not()?;
                lhs = Self::binary(lhs, BinOp::And, rhs);
            } else if self.eat(&Tok::Nand) {
                let rhs = self.not()?;
                lhs = Self::gate("nand", lhs, rhs);
            } else {
                return Ok(lhs);
            }
        }
    }

    fn not(&mut self) -> R<Expr> {
        if self.peek() == &Tok::Not {
            let start = self.bump().span;
            let operand = self.not()?;
            let span = start.to(operand.span);
            return Ok(Expr {
                kind: ExprKind::Unary(UnOp::Not, Box::new(operand)),
                span,
            });
        }
        self.fallback()
    }

    fn fallback(&mut self) -> R<Expr> {
        let mut lhs = self.comparison()?;
        while self.eat(&Tok::SlashSlash) {
            let rhs = self.comparison()?;
            lhs = Self::binary(lhs, BinOp::Fallback, rhs);
        }
        Ok(lhs)
    }

    fn comparison(&mut self) -> R<Expr> {
        let lhs = self.range()?;
        let op = match self.peek() {
            Tok::EqEq => BinOp::Eq,
            Tok::Approx => BinOp::Approx,
            Tok::NotEq => BinOp::Ne,
            Tok::Lt => BinOp::Lt,
            Tok::Gt => BinOp::Gt,
            Tok::Le => BinOp::Le,
            Tok::Ge => BinOp::Ge,
            Tok::In => BinOp::In,
            Tok::Assign => return Err(self.unexpected("an operator")),
            _ => return Ok(lhs),
        };
        self.bump();
        let rhs = self.range()?;
        if op == BinOp::In {
            return Ok(Self::binary(lhs, op, rhs));
        }
        // Comparisons chain, as in Raku (D166): `0 < x <= 10` is
        // `0 < x and x <= 10`. An expression has no effects, so the middle
        // one is written twice rather than held.
        let mut out = Self::binary(lhs, op, rhs.clone());
        let mut middle = rhs;
        while let Some(op) = match self.peek() {
            Tok::EqEq => Some(BinOp::Eq),
            Tok::Approx => Some(BinOp::Approx),
            Tok::NotEq => Some(BinOp::Ne),
            Tok::Lt => Some(BinOp::Lt),
            Tok::Gt => Some(BinOp::Gt),
            Tok::Le => Some(BinOp::Le),
            Tok::Ge => Some(BinOp::Ge),
            _ => None,
        } {
            self.bump();
            let next = self.range()?;
            let link = Self::binary(middle, op, next.clone());
            out = Self::binary(out, BinOp::And, link);
            middle = next;
        }
        Ok(out)
    }

    fn range(&mut self) -> R<Expr> {
        // `^5`: the first five, 0 to 4.
        if self.peek() == &Tok::Caret {
            let start = self.bump().span;
            let operand = self.additive()?;
            let span = start.to(operand.span);
            return Ok(Expr {
                kind: ExprKind::Unary(UnOp::UpTo, Box::new(operand)),
                span,
            });
        }
        let lhs = self.concat()?;
        let op = match self.peek() {
            Tok::DotDot => BinOp::Range,
            Tok::DotDotCaret => BinOp::RangeEx,
            Tok::CaretDotDot => BinOp::RangeFrom,
            Tok::CaretDotDotCaret => BinOp::RangeBoth,
            _ => return Ok(lhs),
        };
        self.bump();
        let rhs = self.concat()?;
        Ok(Self::binary(lhs, op, rhs))
    }

    /// `a ++ b`: one after the other. Looser than `xx`, as Raku's
    /// concatenation is than its replication, so `[1] ++ 0 xx 2` is
    /// `[1, 0, 0]`.
    fn concat(&mut self) -> R<Expr> {
        let mut lhs = self.repeat()?;
        while self.eat(&Tok::PlusPlus) {
            let rhs = self.repeat()?;
            lhs = Self::gate("++", lhs, rhs);
        }
        Ok(lhs)
    }

    /// `a xx n`: `a`, `n` times over. Looser than a sum, as in Raku, so
    /// `1 + 1 xx 3` is `[2, 2, 2]`.
    fn repeat(&mut self) -> R<Expr> {
        let mut lhs = self.additive()?;
        while self.eat(&Tok::Xx) {
            let rhs = self.additive()?;
            lhs = Self::gate("xx", lhs, rhs);
        }
        Ok(lhs)
    }

    /// `value ± uncertainty`: tighter than a power, as it is the tightest
    /// of the operators, so `10 ± 0.1 ** 2` is `(10 ± 0.1) ** 2` and
    /// `2 * 3 ± 0.1` is `2 * (3 ± 0.1)`.
    fn plus_minus(&mut self) -> R<Expr> {
        let lhs = self.postfix()?;
        if self.eat(&Tok::PlusMinus) {
            let rhs = self.postfix()?;
            return Ok(Self::binary(lhs, BinOp::PlusMinus, rhs));
        }
        Ok(lhs)
    }

    fn additive(&mut self) -> R<Expr> {
        let mut lhs = self.multiplicative()?;
        loop {
            let op = match self.peek() {
                Tok::Plus => BinOp::Add,
                Tok::Minus => BinOp::Sub,
                // Bitwise or and xor bind as a sum does, as in Raku (D139).
                Tok::PlusPipe => BinOp::BitOr,
                Tok::PlusCaret => BinOp::BitXor,
                _ => return Ok(lhs),
            };
            self.bump();
            let rhs = self.multiplicative()?;
            lhs = Self::binary(lhs, op, rhs);
        }
    }

    fn multiplicative(&mut self) -> R<Expr> {
        let mut lhs = self.unary()?;
        loop {
            let op = match self.peek() {
                Tok::Star => BinOp::Mul,
                Tok::Slash => BinOp::Div,
                Tok::Rem => BinOp::Rem,
                // And the bitwise and and the shifts as a product does.
                Tok::PlusAmp => BinOp::BitAnd,
                Tok::PlusLt => BinOp::Shl,
                Tok::PlusGt => BinOp::Shr,
                _ => return Ok(self.with_unit(lhs)),
            };
            self.bump();
            let rhs = self.unary()?;
            lhs = Self::binary(lhs, op, rhs);
        }
    }

    /// A bare unit symbol after a term multiplies the whole product before
    /// it by one of that unit: `pi rad`, `pi/2 rad`, `tau rad`. A unit
    /// written against a number, as `2rad`, is a literal and never gets
    /// here. The symbol must be a unit and not a call, so `pi min(a, b)` is
    /// still an error.
    fn with_unit(&mut self, lhs: Expr) -> Expr {
        let Tok::Ident(name) = self.peek().clone() else {
            return lhs;
        };
        // `5 kg` stays an error: only a name or a call makes it a product.
        if is_plain_number(&lhs) {
            return lhs;
        }
        // The symbol and what runs on from it, as `rad.s^-1`: a `.` and a
        // name that is not called, and a `^` and a whole exponent.
        let tok = |k: usize| self.toks.get(self.pos + k).map(|t| &t.tok);
        if matches!(tok(1), Some(Tok::LParen | Tok::LBracket)) {
            return lhs;
        }
        let mut text = name;
        let mut used = 1;
        loop {
            if let (Some(Tok::Dot), Some(Tok::Ident(n)), after) =
                (tok(used), tok(used + 1), tok(used + 2))
                && !matches!(after, Some(Tok::LParen | Tok::LBracket))
            {
                text.push('.');
                text.push_str(n);
                used += 2;
                continue;
            }
            if tok(used) == Some(&Tok::Caret) {
                let (sign, at) = if tok(used + 1) == Some(&Tok::Minus) {
                    ("-", used + 2)
                } else {
                    ("", used + 1)
                };
                if let Some(Tok::Int(n, _)) = tok(at) {
                    text.push_str(&format!("^{sign}{n}"));
                    used = at + 1;
                    continue;
                }
            }
            break;
        }
        let Ok(unit) = siquant::Unit::parse(&text, siquant::Scope::Live) else {
            return lhs;
        };
        let first = self.span();
        for _ in 0..used {
            self.bump();
        }
        let span = first.to(self.prev_span());
        let one = Expr {
            kind: ExprKind::Lit(Lit::Quantity(1.0, 0.0, unit)),
            span,
        };
        Self::binary(lhs, BinOp::Mul, one)
    }

    fn unary(&mut self) -> R<Expr> {
        let op = match self.peek() {
            Tok::Minus => UnOp::Neg,
            Tok::PlusCaret => UnOp::BitNot,
            _ => return self.power(),
        };
        let start = self.bump().span;
        let operand = self.unary()?;
        let span = start.to(operand.span);
        Ok(Expr {
            kind: ExprKind::Unary(op, Box::new(operand)),
            span,
        })
    }

    fn power(&mut self) -> R<Expr> {
        let base = self.plus_minus()?;
        if self.eat(&Tok::Pow) {
            let exponent = self.unary()?;
            return Ok(Self::binary(base, BinOp::Pow, exponent));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.primary()?;
        loop {
            if self.eat(&Tok::LBracket) {
                let mut slots = Vec::new();
                loop {
                    let slot = if matches!(self.peek(), Tok::Semi | Tok::RBracket) {
                        None
                    } else {
                        let e = self.expr()?;
                        Some(self.by(e)?)
                    };
                    slots.push(slot);
                    if self.eat(&Tok::Semi) {
                        continue;
                    }
                    self.expect(Tok::RBracket, "`;` or `]`")?;
                    break;
                }
                let span = e.span.to(self.prev_span());
                e = Expr {
                    kind: ExprKind::Index(Box::new(e), slots),
                    span,
                };
            } else if self.eat(&Tok::Dot) {
                let (name, name_span) = self.ident("a column or method name after `.`")?;
                if self.eat(&Tok::LParen) {
                    let start = e.span;
                    let mut args = vec![e];
                    args.extend(self.args()?);
                    e = Expr {
                        kind: ExprKind::Call(name, name_span, args),
                        span: start.to(self.prev_span()),
                    };
                } else {
                    let span = e.span.to(name_span);
                    e = Expr {
                        kind: ExprKind::Field(Box::new(e), name, name_span),
                        span,
                    };
                }
            } else {
                return Ok(e);
            }
        }
    }

    /// A fraction written out: `<1/10>`, `<-3/4>`, `<2 3/4>` or `<3>`. It is
    /// a `Fraction` literal, as `1/10` is in a cell, where in a formula a bare
    /// `1/10` is a quotient.
    fn fraction(&mut self) -> R<Expr> {
        let start = self.span();
        // A comma before the closing `>` makes it a point, `<51.5074,-0.1278>`,
        // which no fraction has.
        let point = self.toks[self.pos + 1..]
            .iter()
            .map(|t| &t.tok)
            .take_while(|t| !matches!(t, Tok::Gt | Tok::Eof))
            .any(|t| matches!(t, Tok::Comma));
        if point {
            return self.gps_literal(start);
        }
        // `<red>`: a CSS named color.
        if let Some(Tok::Ident(name)) = self.toks.get(self.pos + 1).map(|t| t.tok.clone())
            && self
                .toks
                .get(self.pos + 2)
                .is_some_and(|t| t.tok == Tok::Gt)
        {
            let Some(mut color) = crate::color::named(&name) else {
                return Err(Diagnostic::new(
                    self.toks[self.pos + 1].span,
                    format!("`{name}` is not a color name"),
                ));
            };
            color.written = Some(format!("<{name}>").into());
            self.bump();
            self.bump();
            return Ok(Expr {
                kind: ExprKind::Lit(Lit::Color(std::sync::Arc::new(color))),
                span: start.to(self.bump().span),
            });
        }
        self.bump();
        let negative = self.eat(&Tok::Minus);
        let whole = |t: &Tok| match t {
            Tok::Int(n, crate::types::Base::Dec) => Some(*n),
            _ => None,
        };
        let bad =
            |p: &Self| Err(p.unexpected("a fraction such as `<1/10>` or `<2 3/4>`, closed by `>`"));
        let Some(first) = whole(self.peek()) else {
            // A decimal on its own, `<0.5>`, is the fraction it is.
            if let Tok::Decimal(r) = self.peek().clone() {
                self.bump();
                return self.fraction_of(start, negative, Some(Rat::from_dec(r)));
            }
            return bad(self);
        };
        self.bump();
        // `<3>`, `<1/10>` or `<2 3/4>`.
        let value = if let Some(n) = whole(self.peek()) {
            self.bump();
            if !self.eat(&Tok::Slash) {
                return bad(self);
            }
            let Some(d) = whole(self.peek()) else {
                return bad(self);
            };
            let d_span = self.bump().span;
            let part = self.quotient(n, d, d_span)?;
            Some(Rat::from_i64(first).add(&part))
        } else if self.eat(&Tok::Slash) {
            let Some(d) = whole(self.peek()) else {
                return bad(self);
            };
            let d_span = self.bump().span;
            Some(self.quotient(first, d, d_span)?)
        } else {
            Some(Rat::from_i64(first))
        };
        self.fraction_of(start, negative, value)
    }

    /// `<51.5074,-0.1278>`: a point on the Earth, which is `GPS(lat, lon)`
    /// of the two numbers.
    fn gps_literal(&mut self, start: Span) -> R<Expr> {
        self.bump();
        let bad = |p: &Self| {
            Err(p.unexpected("a point such as `<51.5074,-0.1278>`: a latitude and a longitude"))
        };
        let mut parts = Vec::new();
        for i in 0..2 {
            let negative = self.eat(&Tok::Minus);
            let from = self.span();
            let lit = match self.peek().clone() {
                Tok::Int(n, crate::types::Base::Dec) => {
                    Lit::Int(if negative { -n } else { n }, crate::types::Base::Dec)
                }
                Tok::Decimal(r) => match if negative { r.checked_neg() } else { Some(r) } {
                    Some(r) => Lit::Decimal(r),
                    None => return bad(self),
                },
                _ => return bad(self),
            };
            let span = from.to(self.bump().span);
            parts.push(Expr {
                kind: ExprKind::Lit(lit),
                span,
            });
            if i == 0 && !self.eat(&Tok::Comma) {
                return bad(self);
            }
        }
        if self.peek() != &Tok::Gt {
            return Err(self.unexpected("`>` to close the point"));
        }
        let span = start.to(self.bump().span);
        let (
            Some(Expr {
                kind: ExprKind::Lit(lat),
                ..
            }),
            Some(Expr {
                kind: ExprKind::Lit(lon),
                ..
            }),
        ) = (parts.first().cloned(), parts.get(1).cloned())
        else {
            return bad(self);
        };
        let dec = |l: Lit| match l {
            Lit::Int(n, _) => Some(Dec::from_i64(n)),
            Lit::Decimal(r) => Some(r),
            _ => None,
        };
        let (Some(lat), Some(lon)) = (dec(lat), dec(lon)) else {
            return bad(self);
        };
        if lat.to_f64().abs() > 90.0 || lon.to_f64().abs() > 180.0 {
            return Err(Diagnostic::new(
                span,
                "a latitude is within 90 degrees and a longitude within 180",
            ));
        }
        Ok(Expr {
            kind: ExprKind::Lit(Lit::Gps(lat, lon)),
            span,
        })
    }

    /// `n/d` as an exact rational, or the error of a zero denominator.
    fn quotient(&self, n: i64, d: i64, span: Span) -> R<Rat> {
        Rat::new(n as i128, d as i128)
            .ok_or_else(|| Diagnostic::new(span, "a fraction has a denominator that is not zero"))
    }

    /// Close a fraction at `>`, as the `Fraction` of `value`.
    fn fraction_of(&mut self, start: Span, negative: bool, value: Option<Rat>) -> R<Expr> {
        if self.peek() != &Tok::Gt {
            return Err(self.unexpected("`>` to close the fraction"));
        }
        let end = self.bump().span;
        let span = start.to(end);
        let Some(value) = value.map(|v| if negative { v.neg() } else { v }) else {
            return Err(Diagnostic::new(span, "this fraction is too large"));
        };
        Ok(Expr {
            kind: ExprKind::Lit(Lit::Fraction(std::sync::Arc::new(value))),
            span,
        })
    }

    fn primary(&mut self) -> R<Expr> {
        let span = self.span();
        let lit = |kind: Lit| ExprKind::Lit(kind);
        let kind = match self.peek().clone() {
            Tok::Int(n, b) => lit(Lit::Int(n, b)),
            Tok::Decimal(r) => lit(Lit::Decimal(r)),
            Tok::Percent(r) => lit(Lit::Percent(r)),
            Tok::Float(f) => lit(Lit::Float(f)),
            Tok::Imag(f) => lit(Lit::Complex(0.0, f)),
            Tok::Scientific(v, s) => lit(Lit::Scientific(v, s)),
            Tok::Quantity(v, s, u) => lit(Lit::Quantity(v, s, u)),
            Tok::Str(s) => lit(Lit::String(s)),
            Tok::Template(parts) => {
                // `concat` of its text and expressions, which writes each as
                // text: `` `a {x}` `` is `concat('a ', x)`.
                let mut args = Vec::new();
                for part in parts {
                    args.push(match part {
                        crate::lexer::TPart::Text(t) => Expr {
                            kind: ExprKind::Lit(Lit::String(t)),
                            span,
                        },
                        crate::lexer::TPart::Expr(source, at) => parse_expr(&source, span.src, at)?,
                    });
                }
                self.bump();
                return Ok(Expr {
                    kind: ExprKind::Call("concat".into(), span, args),
                    span,
                });
            }
            Tok::Text(s) => {
                return Err(Diagnostic::new(span, "strings in OMX are in single quotes")
                    .with_help(format!(
                        "write {}; double quotes are for text in a table cell",
                        crate::lexer::quoted(&s)
                    )));
            }
            Tok::Date(d) => lit(Lit::Date(d)),
            Tok::Clock(t) => lit(Lit::Clock(t)),
            Tok::Datetime(t) => lit(Lit::Datetime(t)),
            Tok::Duration(t) => lit(Lit::Duration(t)),
            Tok::True => lit(Lit::Boolean(true)),
            Tok::False => lit(Lit::Boolean(false)),
            Tok::Star => ExprKind::Cursor,
            // A leading `.`, as `.Revenue.sum()`: the current sheet, with the
            // dot left for `postfix` to read as the field access.
            Tok::Dot => {
                return Ok(Expr {
                    kind: ExprKind::Own,
                    span: Span::new(span.src, span.start as usize, span.start as usize),
                });
            }
            Tok::Lt => return self.fraction(),
            Tok::Dollar => {
                self.bump();
                if !self.eat(&Tok::Minus) {
                    return Err(Diagnostic::new(
                        span.to(self.span()),
                        "a back-reference counts backwards",
                    )
                    .with_help("write `$-1` for the term before this one"));
                }
                let Tok::Int(n, _) = self.peek().clone() else {
                    return Err(self.unexpected("a whole number of terms to go back"));
                };
                self.bump();
                let Ok(n) = u32::try_from(n) else {
                    return Err(Diagnostic::new(
                        span.to(self.prev_span()),
                        "a back-reference goes back too far",
                    ));
                };
                if n == 0 {
                    return Err(Diagnostic::new(
                        span.to(self.prev_span()),
                        "a back-reference goes back at least one term",
                    )
                    .with_help("`$-1` is the term before this one"));
                }
                return Ok(Expr {
                    kind: ExprKind::Back(n),
                    span: span.to(self.prev_span()),
                });
            }
            Tok::Ident(name) => {
                self.bump();
                if self.eat(&Tok::LParen) {
                    let args = self.args()?;
                    return Ok(Expr {
                        kind: ExprKind::Call(name, span, args),
                        span: span.to(self.prev_span()),
                    });
                }
                return Ok(Expr {
                    kind: ExprKind::Name(name),
                    span,
                });
            }
            Tok::LParen => {
                self.bump();
                let inner = self.expr()?;
                self.expect(Tok::RParen, "`)`")?;
                return Ok(Expr {
                    kind: inner.kind,
                    span: span.to(self.prev_span()),
                });
            }
            Tok::LBracket => {
                self.bump();
                let mut items = Vec::new();
                // `[Revenue; *-1]`, with a `;` or a row cursor, is an index
                // into the current sheet; anything else is a vector.
                let mut first = None;
                if !matches!(self.peek(), Tok::Semi | Tok::RBracket) {
                    first = Some(self.expr()?);
                }
                let cursor = first.as_ref().is_some_and(|e| match &e.kind {
                    ExprKind::Cursor => true,
                    ExprKind::Binary(BinOp::Add | BinOp::Sub, l, _) => {
                        matches!(l.kind, ExprKind::Cursor)
                    }
                    _ => false,
                });
                if matches!(self.peek(), Tok::Semi)
                    || (cursor && !matches!(self.peek(), Tok::Comma))
                {
                    // `[*-1 by Region]`, a cursor and its partition alone.
                    let first = match first {
                        Some(e) if cursor => Some(self.by(e)?),
                        other => other,
                    };
                    let mut slots = vec![first];
                    while self.eat(&Tok::Semi) {
                        slots.push(if matches!(self.peek(), Tok::Semi | Tok::RBracket) {
                            None
                        } else {
                            let e = self.expr()?;
                            Some(self.by(e)?)
                        });
                    }
                    self.expect(Tok::RBracket, "`;` or `]`")?;
                    let own = Expr {
                        kind: ExprKind::Own,
                        span: Span::new(span.src, span.start as usize, span.start as usize),
                    };
                    return Ok(Expr {
                        kind: ExprKind::Index(Box::new(own), slots),
                        span: span.to(self.prev_span()),
                    });
                }
                if let Some(e) = first {
                    items.push(e);
                    while self.eat(&Tok::Comma) {
                        items.push(self.expr()?);
                    }
                }
                self.expect(Tok::RBracket, "`,` or `]`")?;
                return Ok(Expr {
                    kind: ExprKind::VecLit(items),
                    span: span.to(self.prev_span()),
                });
            }
            Tok::If => {
                self.bump();
                let cond = self.expr()?;
                self.expect(Tok::Then, "`then`")?;
                let then = self.expr()?;
                self.expect(Tok::Else, "`else`")?;
                let otherwise = self.or()?;
                let span = span.to(otherwise.span);
                return Ok(Expr {
                    kind: ExprKind::If(Box::new(cond), Box::new(then), Box::new(otherwise)),
                    span,
                });
            }
            _ => return Err(self.unexpected("a value")),
        };
        self.bump();
        Ok(Expr { kind, span })
    }
}

/// Whether an expression is made of literals alone.
fn is_plain_number(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Lit(_) => true,
        ExprKind::Unary(_, x) => is_plain_number(x),
        ExprKind::Binary(_, a, b) => is_plain_number(a) && is_plain_number(b),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> R<Expr> {
        parse_expr(s, 0, 0)
    }

    #[test]
    fn a_point_is_written_in_angle_brackets() {
        // `<lat,lon>` is a point, and a fraction has no comma.
        let point = |s: &str| match parse(s).unwrap().kind {
            ExprKind::Lit(Lit::Gps(lat, lon)) => Some((lat.to_f64(), lon.to_f64())),
            _ => None,
        };
        assert_eq!(point("<51.5074,-0.1278>"), Some((51.5074, -0.1278)));
        assert_eq!(point("<-33, 151>"), Some((-33.0, 151.0)));
        assert_eq!(point("<1/3>"), None);
        assert!(parse("<51.5074,>").is_err());
        assert!(parse("<1,2,3>").is_err());
        assert!(parse("<a,b>").is_err());
        assert!(parse("<95,0>").is_err());
        // Comparison is still comparison.
        assert!(parse("f(a < b, c > d)").is_ok());
    }

    #[test]
    fn comparisons_chain() {
        // The shape without the spans, which differ between the two.
        let shown = |s: &str| {
            let text = format!("{:?}", parse(s).unwrap().kind);
            let mut out = String::new();
            let mut rest = text.as_str();
            while let Some(at) = rest.find("Span {") {
                out.push_str(&rest[..at]);
                rest = &rest[at + rest[at..].find('}').unwrap() + 1..];
            }
            out + rest
        };
        // `0 < x <= 10` is `0 < x and x <= 10`.
        let chained = shown("0 < x <= 10");
        assert_eq!(chained, shown("0 < x and x <= 10"));
        assert_eq!(shown("a < b < c < d"), shown("a < b and b < c and c < d"));
        assert_eq!(shown("a == b != c"), shown("a == b and b != c"));
        // `in` takes one side each.
        assert!(parse("a in b in c").is_err());
        assert!(parse("a < b in c").is_err());
    }

    #[test]
    fn repeat_and_concat_bind_as_raku() {
        let call = |e: &Expr| match &e.kind {
            ExprKind::Call(name, _, args) => (name.clone(), args.clone()),
            other => panic!("{other:?}"),
        };
        // `1 + 1 xx 3` is `(1 + 1) xx 3`.
        let (name, args) = call(&parse("1 + 1 xx 3").unwrap());
        assert_eq!(name, "xx");
        assert!(matches!(args[0].kind, ExprKind::Binary(BinOp::Add, ..)));
        // `a ++ b xx 2` is `a ++ (b xx 2)`.
        let (name, args) = call(&parse("a ++ b xx 2").unwrap());
        assert_eq!(name, "++");
        assert_eq!(call(&args[1]).0, "xx");
        // A range is looser than both.
        assert!(matches!(
            parse("1 .. 2 xx 3").unwrap().kind,
            ExprKind::Binary(BinOp::Range, ..)
        ));
    }

    #[test]
    fn raku_conditional_is_if() {
        let shown = |s: &str| {
            let text = format!("{:?}", parse(s).unwrap().kind);
            let mut out = String::new();
            let mut rest = text.as_str();
            while let Some(at) = rest.find("Span {") {
                out.push_str(&rest[..at]);
                rest = &rest[at + rest[at..].find('}').unwrap() + 1..];
            }
            out + rest
        };
        assert_eq!(shown("a > 0 ?? 1 !! 2"), shown("if a > 0 then 1 else 2"));
        // The condition is all before `??`, and it nests to the right.
        assert_eq!(
            shown("a and b ?? 1 !! c ?? 2 !! 3"),
            shown("if a and b then 1 else if c then 2 else 3")
        );
        let err = parse("a ?? 1").unwrap_err();
        assert!(err.help.as_deref().unwrap().contains("?? a !!"), "{err:?}");
    }

    #[test]
    fn code_takes_single_quotes() {
        assert!(matches!(
            parse("Name // 'Unknown'").unwrap().kind,
            ExprKind::Binary(BinOp::Fallback, ..)
        ));
        let err = parse("Name // \"Unknown\"").unwrap_err();
        assert_eq!(err.message, "strings in OMX are in single quotes");
        assert!(err.help.as_deref().unwrap().contains("'Unknown'"));
        assert_eq!((err.span.start, err.span.end), (8, 17));
    }

    #[test]
    fn shapes() {
        assert!(matches!(
            parse("Sales[Revenue; *-1] // 0").unwrap().kind,
            ExprKind::Binary(BinOp::Fallback, ..)
        ));
        assert!(matches!(
            parse("Sales[; 1]").unwrap().kind,
            ExprKind::Index(_, slots) if slots.len() == 2 && slots[0].is_none()
        ));
        assert!(matches!(
            parse("Sales |> filter(Region == 'UK') |> sum()").unwrap().kind,
            ExprKind::Call(name, _, args) if name == "sum" && args.len() == 1
        ));
        assert!(matches!(
            parse("-2 ** 2").unwrap().kind,
            ExprKind::Unary(UnOp::Neg, _)
        ));
        assert!(matches!(
            parse("0^..10").unwrap().kind,
            ExprKind::Binary(BinOp::RangeFrom, ..)
        ));
        assert!(matches!(
            parse("3 in ^5").unwrap().kind,
            ExprKind::Binary(BinOp::In, _, r) if matches!(r.kind, ExprKind::Unary(UnOp::UpTo, _))
        ));
        // The bitwise operators bind as Raku binds them (D139): a flag test
        // needs no brackets, and a shift goes before a mask.
        assert!(matches!(
            parse("F +& 4 == 4").unwrap().kind,
            ExprKind::Binary(BinOp::Eq, l, _) if matches!(l.kind, ExprKind::Binary(BinOp::BitAnd, ..))
        ));
        assert!(matches!(
            parse("a +| b +& c").unwrap().kind,
            ExprKind::Binary(BinOp::BitOr, _, r) if matches!(r.kind, ExprKind::Binary(BinOp::BitAnd, ..))
        ));
        assert!(matches!(
            parse("+^a +^ b").unwrap().kind,
            ExprKind::Binary(BinOp::BitXor, l, _) if matches!(l.kind, ExprKind::Unary(UnOp::BitNot, _))
        ));
    }

    #[test]
    fn single_equals_suggests_double() {
        let err = parse("Sales[; Region = 'UK']").unwrap_err();
        assert!(err.help.unwrap().contains("=="));
    }
}
