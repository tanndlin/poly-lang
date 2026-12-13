use crate::{
    ast::{
        Assignment, AtomType, BinaryOp, Expression, ExpressionKind, OperatorType, PostfixOp,
        Statement, StatementOrExpression, UnaryOp,
    },
    error::At,
    lex::LexerAtomType,
    parse::{
        ParseError, ParseErrorKind, Parser, expected, expected_at,
        parse_statement::{parse_block_expression, parse_concrete_generics, parse_type},
    },
    types::{Span, Token},
};

/// Parses an expression, then treats it as the lhs of an assignment if an assign op follows.
pub fn parse_expression_or_assignment(
    tokens: &mut Parser,
) -> Result<StatementOrExpression, ParseError> {
    let expression = parse_expression(tokens, 0)?;

    let is_assign = matches!(
        tokens.peek().map(|tok| &tok.token_type),
        Some(Token::Op(op)) if op.as_assign().is_some()
    );

    Ok(if is_assign {
        Statement::Assignment(parse_assignment_with_lhs(tokens, expression)?).into()
    } else {
        expression.into()
    })
}

fn parse_assignment_with_lhs(
    tokens: &mut Parser,
    lhs: Expression,
) -> Result<Assignment, ParseError> {
    if !lhs.is_place() {
        return Err(ParseErrorKind::InvalidAssignTarget(lhs.to_string()).at(lhs.span));
    }

    let tok = tokens.next_or_eof("assignment operator")?;
    let Some(op) = (match &tok.token_type {
        Token::Op(op) => op.as_assign(),
        Token::Atom(_) => None,
    }) else {
        return Err(expected("assignment operator", tok));
    };

    Ok(Assignment {
        lhs,
        op,
        expression: parse_expression(tokens, 0)?,
    })
}

pub fn parse_expression(tokens: &mut Parser, min_bp: u8) -> Result<Expression, ParseError> {
    parse_expression_with(tokens, min_bp, true)
}

pub fn parse_condition(tokens: &mut Parser) -> Result<Expression, ParseError> {
    parse_expression_with(tokens, 0, false)
}

fn parse_expression_with(
    tokens: &mut Parser,
    min_bp: u8,
    allow_struct: bool,
) -> Result<Expression, ParseError> {
    tokens.nested("expression", |tokens| {
        parse_expression_at_depth(tokens, min_bp, allow_struct)
    })
}

fn parse_expression_at_depth(
    tokens: &mut Parser,
    min_bp: u8,
    allow_struct: bool,
) -> Result<Expression, ParseError> {
    if let Some(expression) = parse_block_expression(tokens)? {
        return Ok(expression);
    }

    let token = tokens.next_or_eof("expression")?;

    let mut lhs = match token.token_type {
        Token::Atom(LexerAtomType::Identifier(s)) => {
            parse_identifier_or_function_call_or_struct(tokens, s, token.span, allow_struct)?
        }
        Token::Atom(it) => {
            let atom =
                AtomType::try_from(it).map_err(|it| expected_at("expression", it, token.span))?;
            Expression::new(ExpressionKind::Atom(atom), token.span)
        }
        Token::Op(OperatorType::OpenParen) => {
            let lhs = parse_expression(tokens, 0)?;
            tokens.expect(")")?;
            lhs
        }
        Token::Op(op) => {
            let op =
                UnaryOp::try_from(op).map_err(|op| expected_at("expression", op, token.span))?;
            let rhs = parse_expression_with(tokens, UnaryOp::BINDING_POWER, allow_struct)?;
            if op == UnaryOp::AddressOf && !rhs.is_place() {
                return Err(ParseErrorKind::NotAddressable(rhs.to_string()).at(rhs.span));
            }
            Expression::new(ExpressionKind::unary(op, rhs), token.span)
        }
    };
    lhs.span = token.span.to(tokens.last_span());

    while let Some(op_token) = tokens.peek() {
        let Token::Op(op) = &op_token.token_type else {
            break;
        };

        if let OperatorType::OpenBracket | OperatorType::Dot | OperatorType::Arrow = op {
            const ACCESS_BINDING_POWER: u8 = 13;
            if ACCESS_BINDING_POWER < min_bp {
                break;
            }

            let is_index = matches!(op, OperatorType::OpenBracket);
            let is_arrow = matches!(op, OperatorType::Arrow);
            tokens.next_nested()?;
            let span = lhs.span;
            if is_arrow {
                lhs = Expression::new(ExpressionKind::unary(UnaryOp::Deref, lhs), span);
            }
            let kind = if is_index {
                let index = parse_expression(tokens, 0)?;
                tokens.expect("]")?;
                ExpressionKind::index(lhs, index)
            } else {
                if !lhs.is_place() {
                    return Err(ParseErrorKind::NotAddressable(lhs.to_string()).at(span));
                }
                let token = tokens.next_or_eof("field name")?;
                let Token::Atom(LexerAtomType::Identifier(field_name)) = &token.token_type else {
                    return Err(expected("field name", token));
                };
                ExpressionKind::struct_access(lhs, field_name.clone())
            };
            lhs = Expression::new(kind, span.to(tokens.last_span()));
            continue;
        }

        if let OperatorType::Cast = op {
            const CAST_BINDING_POWER: u8 = 10;
            if CAST_BINDING_POWER < min_bp {
                break;
            }

            tokens.next_nested()?;
            let cast_type = parse_type(tokens)?;
            let span = lhs.span.to(tokens.last_span());
            lhs = Expression::new(ExpressionKind::cast(lhs, cast_type), span);
            continue;
        }

        if let Some(op) = PostfixOp::from_token(op) {
            if PostfixOp::BINDING_POWER < min_bp {
                break;
            }
            tokens.next_nested()?;
            if !lhs.is_place() {
                return Err(ParseErrorKind::InvalidAssignTarget(lhs.to_string()).at(lhs.span));
            }

            let span = lhs.span.to(tokens.last_span());
            lhs = Expression::new(ExpressionKind::postfix(op, lhs), span);
            continue;
        }

        if let Some(op) = BinaryOp::from_token(op) {
            let (l_bp, r_bp) = op.binding_power();
            if l_bp < min_bp {
                break;
            }
            tokens.next_nested()?;
            let rhs = parse_expression_with(tokens, r_bp, allow_struct)?;
            let span = lhs.span.to(tokens.last_span());
            lhs = Expression::new(ExpressionKind::binary(op, lhs, rhs), span);
            continue;
        }

        break;
    }

    Ok(lhs)
}

fn parse_identifier_or_function_call_or_struct(
    tokens: &mut Parser,
    s: String,
    span: Span,
    allow_struct: bool,
) -> Result<Expression, ParseError> {
    if matches!(s.as_str(), "true" | "false") {
        return Ok(Expression::new(
            ExpressionKind::Atom(AtomType::Boolean(s == "true")),
            span,
        ));
    }

    if s == "null" {
        return Ok(Expression::new(ExpressionKind::Atom(AtomType::Null), span));
    }

    Ok(match tokens.peek().map(|t| &t.token_type) {
        Some(Token::Op(OperatorType::OpenParen)) if s == "sizeof" => {
            tokens.expect("(")?;
            let sized_type = parse_type(tokens)?;
            tokens.expect(")")?;
            Expression::new(ExpressionKind::SizeOf(sized_type), span)
        }
        Some(Token::Op(OperatorType::OpenParen)) => parse_function_call(tokens, s, span)?,
        Some(Token::Op(OperatorType::OpenCurly)) if allow_struct => {
            parse_struct_instantiation(tokens, s, span)?
        }
        Some(Token::Op(OperatorType::LessThan))
            if allow_struct && starts_generic_struct_instantiation(tokens) =>
        {
            parse_struct_instantiation(tokens, s, span)?
        }
        Some(Token::Op(OperatorType::PathSep)) => parse_enum_variant(tokens, s, span)?,
        _ => Expression::new(
            ExpressionKind::Variable {
                name: s,
                binding: None,
            },
            span,
        ),
    })
}

fn parse_function_call(
    tokens: &mut Parser,
    s: String,
    span: Span,
) -> Result<Expression, ParseError> {
    tokens.expect("(")?;

    let mut args = vec![];
    loop {
        let next = tokens.peek_or_eof(")")?;

        if next.token_type == Token::Op(OperatorType::CloseParen) {
            tokens.next().unwrap();
            break;
        }

        let arg = parse_expression(tokens, 0)?;
        args.push(arg);
        let next = tokens.next_or_eof(", or )")?;
        match next.token_type {
            Token::Op(OperatorType::CloseParen) => break,
            Token::Atom(LexerAtomType::Comma) => (),
            _ => return Err(expected(", or )", next)),
        }
    }

    Ok(Expression::new(ExpressionKind::FunctionCall(s, args), span))
}

fn parse_enum_variant(
    tokens: &mut Parser,
    enum_name: String,
    span: Span,
) -> Result<Expression, ParseError> {
    tokens.expect("::")?;
    let token = tokens.next_or_eof("variant name")?;
    let Token::Atom(LexerAtomType::Identifier(variant_name)) = token.token_type else {
        return Err(expected("variant name", token));
    };

    Ok(Expression::new(
        ExpressionKind::EnumVariant {
            enum_name,
            variant_name,
        },
        span,
    ))
}

fn parse_struct_instantiation(
    tokens: &mut Parser,
    struct_type_name: String,
    span: Span,
) -> Result<Expression, ParseError> {
    let concrete_generics = parse_concrete_generics(tokens)?;
    tokens.expect("{")?;
    let mut fields = vec![];
    loop {
        let next = tokens.peek_or_eof("}")?;
        if next.token_type == Token::Op(OperatorType::CloseCurly) {
            tokens.next().unwrap();
            break;
        }

        let token = tokens.next_or_eof("field name")?;
        let Token::Atom(LexerAtomType::Identifier(field_name)) = &token.token_type else {
            return Err(expected("field name", token));
        };
        let field_name = field_name.clone();

        tokens.expect(":")?;
        let value = parse_expression(tokens, 0)?;
        fields.push((field_name, value));

        let next = tokens.next_or_eof(", or }")?;
        match next.token_type {
            Token::Op(OperatorType::CloseCurly) => break,
            Token::Atom(LexerAtomType::Comma) => (),
            _ => return Err(expected(", or }", next)),
        }
    }

    Ok(Expression::new(
        ExpressionKind::StructInstantiation {
            struct_type_name,
            concrete_generics,
            fields,
        },
        span,
    ))
}

fn starts_generic_struct_instantiation(tokens: &Parser) -> bool {
    let mut depth = 0;
    let mut i = 0;
    while let Some(tok) = tokens.peek_nth(i) {
        match tok.token_type {
            Token::Op(OperatorType::LessThan) => depth += 1,
            Token::Op(OperatorType::GreaterThan) => {
                depth -= 1;
                if depth == 0 {
                    return matches!(
                        tokens.peek_nth(i + 1).map(|tok| &tok.token_type),
                        Some(Token::Op(OperatorType::OpenCurly))
                    );
                }
            }
            Token::Op(OperatorType::Multiply)
            | Token::Atom(LexerAtomType::Identifier(_) | LexerAtomType::Comma) => {}
            _ => return false,
        }
        i += 1;
    }
    false
}
