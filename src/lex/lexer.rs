use crate::{
    ast::{OPERATORS, OperatorType},
    error::At,
    lex::{LexError, LexErrorKind, LexerAtomType, LexerToken, Tokens, cursor::Cursor},
    types::{Position, Span, Token},
};

pub fn lex(input: &str, file: u32) -> Result<Tokens, LexError> {
    let mut lexer = Lexer::new(input, file);
    let tokens = lexer.by_ref().collect::<Result<_, _>>()?;
    Ok(Tokens {
        tokens,
        eof: lexer.span(),
    })
}

pub struct Lexer<'a> {
    chars: Cursor<'a>,
    file: u32,
    start: Span,
}

impl<'a> Lexer<'a> {
    pub fn new(input: &'a str, file: u32) -> Self {
        Lexer {
            chars: Cursor::new(input),
            file,
            start: Span::new(file, Position::default()),
        }
    }

    pub fn span(&self) -> Span {
        self.chars.span(self.file)
    }

    fn token(&mut self, cur: char) -> Result<Token, LexError> {
        Ok(if cur.is_ascii_digit() {
            Token::Atom(LexerAtomType::Number(self.number()?))
        } else if cur.is_alphabetic() || cur == '_' {
            Token::Atom(LexerAtomType::Identifier(self.identifier().to_string()))
        } else if let Some(op) = self.operator() {
            Token::Op(op)
        } else {
            self.chars.next();
            Token::Atom(match cur {
                ';' => LexerAtomType::Semicolon,
                ':' => LexerAtomType::Colon,
                ',' => LexerAtomType::Comma,
                _ => return Err(LexErrorKind::UnknownCharacter(cur).at(self.start)),
            })
        })
    }

    fn number(&mut self) -> Result<f32, LexError> {
        let rest = self.chars.rest();
        self.chars.eat_while(|c| c.is_ascii_digit());
        // Only a dot followed by a digit is a decimal point, so that `0..10` is still a range
        let mut after = self.chars.rest().chars();
        if after.next() == Some('.') && after.next().is_some_and(|c| c.is_ascii_digit()) {
            self.chars.next();
            self.chars.eat_while(|c| c.is_ascii_digit());
        }

        let literal = &rest[..rest.len() - self.chars.rest().len()];
        // Parsing an f32 saturates to infinity instead of failing
        literal
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or_else(|| {
                LexErrorKind::NumberTooLarge(literal.to_string()).at(self.start.to(self.span()))
            })
    }

    fn identifier(&mut self) -> &'a str {
        self.chars.eat_while(|c| c.is_alphanumeric() || c == '_')
    }

    /// Consumes the longest operator at the front of the input, if there is one
    fn operator(&mut self) -> Option<OperatorType> {
        let (symbol, op) = OPERATORS
            .iter()
            .filter(|(symbol, _)| self.chars.rest().starts_with(symbol))
            .max_by_key(|(symbol, _)| symbol.len())?;

        self.chars.eat(symbol).then(|| op.clone())
    }
}

impl Iterator for Lexer<'_> {
    type Item = Result<LexerToken, LexError>;

    fn next(&mut self) -> Option<Self::Item> {
        self.chars.eat_while(char::is_whitespace);
        while self.chars.eat("//") {
            self.chars.eat_while(|c| c != '\n');
            self.chars.eat_while(char::is_whitespace);
        }
        let cur = self.chars.peek()?;
        self.start = self.span();
        Some(
            self.token(cur)
                .map(|token| LexerToken::new(token, self.start.to(self.span()))),
        )
    }
}

#[cfg(test)]
mod test {
    use crate::{
        ast::OperatorType,
        lex::{LexError, LexErrorKind, LexerAtomType, LexerToken, lexer::Lexer},
        types::Token,
    };

    fn tokenize(input: &str) -> Result<Vec<LexerToken>, LexError> {
        Lexer::new(input, 0).collect()
    }

    fn lex(input: &str) -> Vec<Token> {
        tokenize(input)
            .unwrap()
            .into_iter()
            .map(|token| token.token_type)
            .collect()
    }

    fn ident(s: &str) -> Token {
        Token::Atom(LexerAtomType::Identifier(s.to_string()))
    }

    fn num(n: f32) -> Token {
        Token::Atom(LexerAtomType::Number(n))
    }

    fn op(op: OperatorType) -> Token {
        Token::Op(op)
    }

    const SEMI: Token = Token::Atom(LexerAtomType::Semicolon);

    #[test]
    fn lex_number() {
        assert_eq!(lex("123"), [num(123.0)]);
    }

    #[test]
    fn lex_decimal_number() {
        assert_eq!(lex("1.5 0.25"), [num(1.5), num(0.25)]);
    }

    #[test]
    fn lex_range_is_not_decimal() {
        assert_eq!(lex("0..10"), [num(0.0), op(OperatorType::Range), num(10.0)]);
        assert_eq!(
            lex("0.5..=1.5"),
            [num(0.5), op(OperatorType::RangeInclusive), num(1.5)]
        );
    }

    #[test]
    fn lex_identifier() {
        assert_eq!(lex("abc123"), [ident("abc123")]);
    }

    #[test]
    fn lex_identifier_with_underscores() {
        assert_eq!(
            lex("my_var _private __x1_"),
            [ident("my_var"), ident("_private"), ident("__x1_")]
        );
    }

    #[test]
    fn lex_basic_math() {
        assert_eq!(
            lex("abc123+def456"),
            [ident("abc123"), op(OperatorType::Add), ident("def456")]
        );
    }

    #[test]
    fn lex_declaration() {
        assert_eq!(
            lex("let a = 1;"),
            [
                ident("let"),
                ident("a"),
                op(OperatorType::Assign),
                num(1.0),
                SEMI
            ]
        );
    }

    #[test]
    fn lex_operators() {
        use OperatorType::*;

        for (input, expected) in [
            ("+", Add),
            ("-", Subtract),
            ("*", Multiply),
            ("/", Divide),
            ("%", Modulo),
            ("<", LessThan),
            ("<=", LessOrEqual),
            (">", GreaterThan),
            (">=", GreaterOrEqual),
            ("==", Equal),
            ("!=", NotEqual),
            ("!", Not),
            ("||", Or),
            ("&&", And),
            ("+=", AddAssign),
            ("-=", SubAssign),
            ("*=", MulAssign),
            ("/=", DivAssign),
            ("%=", ModAssign),
            ("++", Increment),
            ("--", Decrement),
        ] {
            assert_eq!(lex(input), [op(expected)], "{input}");
        }

        assert_eq!(
            lex("< = > = ! = = <= >= != =="),
            [
                op(LessThan),
                op(Assign),
                op(GreaterThan),
                op(Assign),
                op(Not),
                op(Assign),
                op(Assign),
                op(LessOrEqual),
                op(GreaterOrEqual),
                op(NotEqual),
                op(Equal),
            ]
        );
    }

    #[test]
    fn lex_compound_assignment_statement() {
        assert_eq!(
            lex("a += 1; b -= 2;"),
            [
                ident("a"),
                op(OperatorType::AddAssign),
                num(1.0),
                SEMI,
                ident("b"),
                op(OperatorType::SubAssign),
                num(2.0),
                SEMI,
            ]
        );
    }

    #[test]
    fn lex_compound_assignment_without_spaces() {
        assert_eq!(
            lex("a+=b-=c"),
            [
                ident("a"),
                op(OperatorType::AddAssign),
                ident("b"),
                op(OperatorType::SubAssign),
                ident("c"),
            ]
        );
    }

    #[test]
    fn lex_split_compound_assignment() {
        // Whitespace between the characters means two separate operators
        assert_eq!(
            lex("+ = - ="),
            [
                op(OperatorType::Add),
                op(OperatorType::Assign),
                op(OperatorType::Subtract),
                op(OperatorType::Assign),
            ]
        );
    }

    #[test]
    fn lex_sub_assign_negative_number() {
        assert_eq!(
            lex("a -= -1"),
            [
                ident("a"),
                op(OperatorType::SubAssign),
                op(OperatorType::Subtract),
                num(1.0),
            ]
        );
    }

    #[test]
    fn lex_increment_decrement_statements() {
        assert_eq!(
            lex("a++; b--;"),
            [
                ident("a"),
                op(OperatorType::Increment),
                SEMI,
                ident("b"),
                op(OperatorType::Decrement),
                SEMI,
            ]
        );
    }

    #[test]
    fn lex_split_increment_decrement() {
        // Whitespace between the characters means two separate operators
        assert_eq!(
            lex("+ + - -"),
            [
                op(OperatorType::Add),
                op(OperatorType::Add),
                op(OperatorType::Subtract),
                op(OperatorType::Subtract),
            ]
        );
    }

    #[test]
    fn lex_increment_is_greedy() {
        // Like C, `a+++b` is `a++ + b`
        assert_eq!(
            lex("a+++b"),
            [
                ident("a"),
                op(OperatorType::Increment),
                op(OperatorType::Add),
                ident("b"),
            ]
        );
    }

    #[test]
    fn lex_subtract_negative_needs_space() {
        assert_eq!(lex("5--3"), [num(5.0), op(OperatorType::Decrement), num(3.0)]);
        assert_eq!(
            lex("5 - -3"),
            [
                num(5.0),
                op(OperatorType::Subtract),
                op(OperatorType::Subtract),
                num(3.0),
            ]
        );
    }

    #[test]
    fn lex_semicolon() {
        assert_eq!(lex(";"), [SEMI]);
    }

    #[test]
    fn lex_number_in_whitespace() {
        assert_eq!(lex("   \n\t  42  "), [num(42.0)]);
    }

    #[test]
    fn lex_line_numbers() {
        let lines: Vec<u32> = tokenize("a;\n\nb;\r\nc")
            .unwrap()
            .into_iter()
            .map(|token| token.span.start.line)
            .collect();
        assert_eq!(lines, vec![0, 0, 2, 2, 3]);
    }

    #[test]
    fn lex_columns() {
        let spans: Vec<(u32, u32)> = tokenize("let x = 10;\n  foo(1234);")
            .unwrap()
            .into_iter()
            .map(|token| (token.span.start.line, token.span.start.col))
            .collect();
        assert_eq!(
            spans,
            vec![
                (0, 0),
                (0, 4),
                (0, 6),
                (0, 8),
                (0, 10),
                (1, 2),
                (1, 5),
                (1, 6),
                (1, 10),
                (1, 11),
            ]
        );
    }

    #[test]
    fn reject_number_too_large() {
        let err = tokenize(&"9".repeat(400)).unwrap_err();
        assert!(matches!(err.kind, LexErrorKind::NumberTooLarge(_)));
    }

    #[test]
    fn reject_incomplete_operator() {
        assert!(tokenize("a | b").is_err());
    }

    #[test]
    fn lex_comments() {
        assert_eq!(lex("// nothing here"), []);
        assert_eq!(lex("//"), []);
        assert_eq!(
            lex("a; // trailing\nb;"),
            [ident("a"), SEMI, ident("b"), SEMI]
        );
        assert_eq!(lex("// one\n  // two\r\n\n//three\nx"), [ident("x")]);
        assert_eq!(lex("a//b\nc"), [ident("a"), ident("c")]);
        assert_eq!(
            lex("a / b"),
            [ident("a"), op(OperatorType::Divide), ident("b")]
        );
        assert_eq!(
            lex("a /= b"),
            [ident("a"), op(OperatorType::DivAssign), ident("b")]
        );
    }

    #[test]
    fn lex_positions_after_comment() {
        let spans: Vec<(u32, u32)> = tokenize("// hi\n  x // y\n// z\n y")
            .unwrap()
            .into_iter()
            .map(|token| (token.span.start.line, token.span.start.col))
            .collect();
        assert_eq!(spans, vec![(1, 2), (3, 1)]);
    }
}
