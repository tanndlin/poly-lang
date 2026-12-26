use std::rc::Rc;

use crate::{
    ast::{BinaryOp, Expression, ExpressionKind, Program, UnaryOp},
    error::At,
    type_check::{
        FunctionType, Type, TypeCheckError, TypeCheckErrorKind, TypeScope, infer_type::unify,
    },
    types::Span,
};

pub fn check_types(program: &mut Program) -> Result<(), TypeCheckError> {
    let mut type_scope = TypeScope::default();

    program.block.check_types(&mut type_scope)?;
    Ok(())
}

pub fn check_types_expression<'s>(
    expression: &'s mut Expression,
    type_scope: &mut TypeScope,
) -> Result<&'s Type, TypeCheckError> {
    let span = expression.span;
    let t = match &mut expression.kind {
        ExpressionKind::Variable { name } => type_scope
            .lookup(name)
            .cloned()
            .ok_or_else(|| TypeCheckErrorKind::IdentifierNotFound(name.clone()).at(span)),
        ExpressionKind::Atom(atom_type) => Ok(Type::from(&*atom_type)),
        ExpressionKind::Binary(op, lhs, rhs) => check_binary(*op, lhs, rhs, type_scope),
        ExpressionKind::Unary(UnaryOp::Not, inner) => {
            check_types_expression(inner, type_scope)?;
            Ok(Type::Boolean)
        }
        ExpressionKind::Unary(UnaryOp::Negate, inner) => {
            let got = check_types_expression(inner, type_scope)?.clone();
            expect_type(inner, &Type::Number, &got)?;
            Ok(Type::Number)
        }
        ExpressionKind::Postfix(_, inner) => check_types_expression(inner, type_scope).cloned(),
        ExpressionKind::FunctionCall(function_name, given_args) => {
            check_function_call(span, function_name, given_args, type_scope)
        }
        ExpressionKind::StructInstantiation {
            struct_type_name,
            fields,
        } => check_struct_instantiation(span, struct_type_name, fields, type_scope),
        ExpressionKind::StructAccess { base, field_name } => {
            check_struct_access(span, base, field_name, type_scope)
        }
        ExpressionKind::EnumVariant {
            enum_name,
            variant_name,
        } => check_enum_variant(span, enum_name, variant_name, type_scope),
        ExpressionKind::If(e) => e.check_types(type_scope),
        ExpressionKind::Match(e) => e.check_types(type_scope),
    }?;
    expression.set_etype(t);
    Ok(expression.etype())
}

pub fn check_enum_variant(
    span: Span,
    enum_name: &str,
    variant_name: &str,
    type_scope: &TypeScope,
) -> Result<Type, TypeCheckError> {
    let Some(Type::Enum(enum_def)) = type_scope.lookup(enum_name) else {
        return Err(TypeCheckErrorKind::NotAnEnum(enum_name.to_string()).at(span));
    };

    if enum_def.variant_index(variant_name).is_none() {
        return Err(TypeCheckErrorKind::NoSuchVariant {
            enum_type: enum_def.clone(),
            variant_name: variant_name.to_string(),
        }
        .at(span));
    }

    Ok(Type::Enum(enum_def.clone()))
}

pub fn check_binary(
    op: BinaryOp,
    lhs: &mut Expression,
    rhs: &mut Expression,
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    let lhs_span = lhs.span;
    let rhs_span = rhs.span;
    let lhs_type = check_types_expression(lhs, type_scope)?;
    let rhs_type = check_types_expression(rhs, type_scope)?;

    let combines_solids = match op {
        BinaryOp::Union | BinaryOp::Intersection => true,
        // Also works on numbers, so the left side decides
        BinaryOp::Subtract => *lhs_type == Type::Solid,
        _ => false,
    };
    if combines_solids {
        for (operand_type, span) in [(lhs_type, lhs_span), (rhs_type, rhs_span)] {
            if *operand_type != Type::Solid {
                return Err(
                    TypeCheckErrorKind::mismatch(Type::Solid, operand_type.clone()).at(span),
                );
            }
        }
        return Ok(Type::Solid);
    }

    if let Some((operand_type, span)) = [(lhs_type, lhs_span), (rhs_type, rhs_span)]
        .into_iter()
        .find(|(t, _)| matches!(t, Type::Struct(_) | Type::Solid | Type::Unit))
    {
        return Err(TypeCheckErrorKind::mismatch(Type::Number, operand_type.clone()).at(span));
    }

    let unified = unify(lhs_type, rhs_type)
        .or_else(|| unify(rhs_type, lhs_type))
        .ok_or_else(|| {
            TypeCheckErrorKind::mismatch(lhs_type.clone(), rhs_type.clone()).at(rhs_span)
        })?;

    Ok(if op.returns_boolean() {
        Type::Boolean
    } else {
        unified.clone()
    })
}

pub fn check_function_call(
    span: Span,
    function_name: &str,
    given_args: &mut [Expression],
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    let given_types = given_args
        .iter_mut()
        .map(|a| check_types_expression(a, type_scope).cloned())
        .collect::<Result<Vec<_>, _>>()?;

    let function_type = match type_scope.lookup(function_name) {
        Some(Type::Function(function_type)) => FunctionType::clone(function_type),
        Some(_) => {
            return Err(
                TypeCheckErrorKind::NotCallableIdentifer(function_name.to_string()).at(span),
            );
        }
        None => {
            return Err(TypeCheckErrorKind::IdentifierNotFound(function_name.to_string()).at(span));
        }
    };
    if given_args.len() != function_type.args.len() {
        return Err(TypeCheckErrorKind::IncorrectNumberOfArgs {
            expected: function_type.args.len(),
            given: given_args.len(),
        }
        .at(span));
    }

    given_args
        .iter()
        .zip(given_types)
        .zip(&function_type.args)
        .try_for_each(|((given, got), expected)| expect_type(given, expected, &got))?;
    Ok(function_type.return_type)
}

pub fn check_struct_instantiation(
    span: Span,
    struct_type_name: &str,
    fields: &mut [(String, Expression)],
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    match type_scope.lookup(struct_type_name) {
        Some(Type::Struct(struct_def)) => {
            let struct_def = Rc::clone(struct_def);
            for (field_name, field_expr) in fields.iter_mut() {
                let Some(field) = struct_def.fields.iter().find(|f| f.name == *field_name) else {
                    return Err(TypeCheckErrorKind::NoSuchField {
                        struct_type: struct_def.clone(),
                        field_name: field_name.clone(),
                    }
                    .at(field_expr.span));
                };

                let got = check_types_expression(field_expr, type_scope)?.clone();
                expect_type(field_expr, &field.ftype, &got)?;
            }

            if let Some(missing) = struct_def
                .fields
                .iter()
                .find(|f| !fields.iter().any(|(name, _)| *name == f.name))
            {
                return Err(TypeCheckErrorKind::MissingField {
                    struct_type: struct_def.clone(),
                    field_name: missing.name.clone(),
                }
                .at(span));
            }

            Ok(Type::Struct(struct_def))
        }
        Some(_) => Err(TypeCheckErrorKind::NotAStruct(struct_type_name.to_string()).at(span)),
        None => Err(TypeCheckErrorKind::IdentifierNotFound(struct_type_name.to_string()).at(span)),
    }
}

pub fn check_struct_access(
    span: Span,
    base: &mut Expression,
    field_name: &str,
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    match check_types_expression(base, type_scope)? {
        Type::Struct(struct_type) => struct_type
            .fields
            .iter()
            .find(|f| f.name == field_name)
            .map(|field| field.ftype.clone())
            .ok_or_else(|| {
                TypeCheckErrorKind::NoSuchField {
                    struct_type: struct_type.clone(),
                    field_name: field_name.to_string(),
                }
                .at(span)
            }),
        t => Err(TypeCheckErrorKind::NotAStruct(t.to_string()).at(span)),
    }
}

pub fn expect_type(
    expression: &Expression,
    expected: &Type,
    got: &Type,
) -> Result<(), TypeCheckError> {
    if expected == got {
        Ok(())
    } else {
        Err(TypeCheckErrorKind::mismatch(expected.clone(), got.clone()).at(expression.span))
    }
}

#[cfg(test)]
mod test {
    use crate::{
        ast::{Program, Statement, StatementOrExpression},
        lex::lex,
        parse::parse,
        type_check::{Type, TypeCheckError, TypeCheckErrorKind, check_types},
    };

    const POINT: &str = "struct P { x: number, y: bool }";

    fn check(source: &str) -> Result<(), TypeCheckError> {
        let mut program = parse(lex(source, 0).unwrap()).unwrap();
        check_types(&mut program)
    }

    fn checked(source: &str) -> Program {
        let mut program = parse(lex(source, 0).unwrap()).unwrap();
        check_types(&mut program).unwrap();
        program
    }

    macro_rules! expect_err {
        ($source:expr, $kind:pat $(if $guard:expr)?) => {{
            let source = $source;
            let result = check(&source);
            assert!(
                matches!(result, Err(TypeCheckError { kind: $kind, .. }) $(if $guard)?),
                "expected {} for {source}, got {result:?}",
                stringify!($kind)
            );
        }};
    }

    macro_rules! expect_mismatch {
        ($source:expr) => {
            expect_err!($source, TypeCheckErrorKind::TypeMismatch { .. })
        };
    }

    #[test]
    fn supports_literal_assignments() -> Result<(), TypeCheckError> {
        check("let a: number = 1;")
    }

    #[test]
    fn supports_negative_literal_as_arg() -> Result<(), TypeCheckError> {
        check("def f(a: number, b: number): number {a} let c = -3; f(-1, c); let d: number = -1;")
    }

    #[test]
    fn type_error_for_incorrect_function_arg() {
        expect_mismatch!(
            "def add (a: number, b: number): number {a + b} let a = true; let b = 2; add(a,b);"
        );
    }

    #[test]
    fn supports_boolean_declaration() -> Result<(), TypeCheckError> {
        check("let a: bool = true; let b: bool = false; let c: bool = a;")
    }

    #[test]
    fn type_error_for_boolean_assigned_to_number() {
        expect_mismatch!("let a: number = true;");
    }

    #[test]
    fn type_error_for_number_assigned_to_boolean() {
        expect_mismatch!("let a: bool = 1;");
    }

    #[test]
    fn type_error_for_boolean_function_arg() {
        expect_mismatch!("def f (a: number): number {a} f(true);");
    }

    #[test]
    fn supports_comparison_assigned_to_boolean() -> Result<(), TypeCheckError> {
        check("let a: number = 1; let b: bool = a < 2;")
    }

    #[test]
    fn supports_using_function_params_in_body() -> Result<(), TypeCheckError> {
        check("def f (a: number, i: number): number { let x = a + i; x }")
    }

    #[test]
    fn shadowed_declaration_keeps_its_own_type() {
        assert_eq!(
            for_loop_variable_type("let i: bool = true; for i in 0..10 { let j: number = i; }"),
            Some(Type::Number)
        );
    }

    fn for_loop_variable_type(source: &str) -> Option<Type> {
        let program = checked(source);
        let for_loop = program
            .block
            .children
            .iter()
            .find_map(|child| match child {
                StatementOrExpression::Statement(statement) => match statement.as_ref() {
                    Statement::ForLoop(for_loop) => Some(for_loop),
                    _ => None,
                },
                StatementOrExpression::Expression(_) => None,
            })
            .expect("expected a for loop");
        for_loop.ident_type.clone()
    }

    #[test]
    fn type_error_inside_loop_body() {
        expect_mismatch!("let a: number = 1; while true { let b: bool = a; }");
    }

    #[test]
    fn type_error_for_mismatched_assignment() {
        expect_mismatch!("let a = 1; let b = true; a = b;");
    }

    #[test]
    fn supports_return_matching_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: number): number { return a; }")
    }

    #[test]
    fn supports_implicit_return_matching_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: number, b: number): number { a + b }")
    }

    #[test]
    fn supports_literal_return() -> Result<(), TypeCheckError> {
        check("def one (): number { 1 }")
    }

    #[test]
    fn supports_multiple_returns_matching_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: number, b: number): number { return a; return b; }")
    }

    #[test]
    fn type_error_for_return_not_matching_declared_return_type() {
        expect_mismatch!("def f (a: bool): number { return a; }");
    }

    #[test]
    fn type_error_for_implicit_return_not_matching_declared_return_type() {
        expect_mismatch!("def f (a: number): bool { a }");
    }

    #[test]
    fn type_error_for_number_literal_returned_from_bool_function() {
        expect_mismatch!("def f (): bool { 1 }");
    }

    #[test]
    fn type_error_for_nested_return_not_matching_declared_return_type() {
        expect_mismatch!("def f (a: bool): number { if true { return a; } return 1; }");
    }

    #[test]
    fn type_error_for_empty_body_with_declared_return_type() {
        assert!(check("def f (): number { }").is_err());
    }

    #[test]
    fn type_error_for_missing_return_with_declared_return_type() {
        assert!(check("def f (a: number): number { let b = a + 1; }").is_err());
    }

    #[test]
    fn type_error_for_empty_return_with_declared_return_type() {
        assert!(check("def f (): bool { return; }").is_err());
    }

    #[test]
    fn supports_missing_return_without_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: number) { let b = a + 1; }")
    }

    #[test]
    fn type_error_for_value_returned_from_function_without_return_type() {
        expect_err!(
            "def f (a: number) { return a; }",
            TypeCheckErrorKind::TypeMismatch { ref expected, .. } if **expected == Type::Unit
        );
    }

    #[test]
    fn type_error_for_implicit_return_from_function_without_return_type() {
        expect_err!(
            "def f (a: number) { a }",
            TypeCheckErrorKind::TypeMismatch { ref expected, .. } if **expected == Type::Unit
        );
    }

    #[test]
    fn supports_empty_return_from_function_without_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: number) { if a > 1 { return; } }")
    }

    #[test]
    fn type_error_for_unit_function_result_assigned_to_number() {
        expect_err!(
            "def f () { } let a: number = f();",
            TypeCheckErrorKind::TypeMismatch { ref got, .. } if **got == Type::Unit
        );
    }

    #[test]
    fn supports_expression_range_bounds() -> Result<(), TypeCheckError> {
        check("let k: number = 3; for i in -k..=k * 2 { }")
    }

    #[test]
    fn type_error_for_non_number_range_bounds() {
        expect_err!(
            "for i in true..10 { }",
            TypeCheckErrorKind::TypeMismatch { ref got, .. } if **got == Type::Boolean
        );
    }

    #[test]
    fn supports_correct_number_of_args() -> Result<(), TypeCheckError> {
        check("def add (a: number, b: number): number {a + b} add(1, 2);")
    }

    #[test]
    fn supports_calling_zero_arg_function_with_no_args() -> Result<(), TypeCheckError> {
        check("def f () {} f();")
    }

    #[test]
    fn type_error_for_too_few_args() {
        expect_err!(
            "def add (a: number, b: number): number {a + b} add(1);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 2,
                given: 1
            }
        );
    }

    #[test]
    fn type_error_for_too_many_args() {
        expect_err!(
            "def add (a: number, b: number): number {a + b} add(1, 2, 3);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 2,
                given: 3
            }
        );
    }

    #[test]
    fn type_error_for_no_args_to_function_with_params() {
        expect_err!(
            "def f (a: number) {} f();",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 1,
                given: 0
            }
        );
    }

    #[test]
    fn type_error_for_args_to_zero_arg_function() {
        expect_err!(
            "def f () {} f(1);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 0,
                given: 1
            }
        );
    }

    #[test]
    fn type_error_for_incorrect_number_of_args_in_nested_call() {
        expect_err!(
            "def add (a: number, b: number): number {a + b} let x: number = add(add(1), 2);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 2,
                given: 1
            }
        );
    }

    #[test]
    fn type_error_for_incorrect_number_of_args_inside_function_body() {
        expect_err!(
            "def f (a: number): number {a} def g (): number { f(1, 2) }",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 1,
                given: 2
            }
        );
    }

    #[test]
    fn type_error_for_calling_unknown_function() {
        expect_err!(
            "f(1);",
            TypeCheckErrorKind::IdentifierNotFound(ref name) if name == "f"
        );
    }

    #[test]
    fn supports_builtin_box() -> Result<(), TypeCheckError> {
        check("def cube(n: number): solid { box(n, n, n) } let a: solid = cube(2); export a;")
    }

    #[test]
    fn type_error_for_negating_non_number() {
        expect_mismatch!("-sphere(1);");
        expect_mismatch!("-true;");
        expect_mismatch!("def f() {} -f();");
    }

    #[test]
    fn type_error_for_exporting_non_solid() {
        expect_mismatch!("export 5;");
        expect_mismatch!("export lid = 5;");
        expect_mismatch!("def f() {} export f();");
    }

    #[test]
    fn type_error_for_unit_in_binary_op() {
        expect_mismatch!("def f() {} f() + f();");
    }

    #[test]
    fn combining_solids_needs_solids() -> Result<(), TypeCheckError> {
        expect_mismatch!("1 | 2;");
        expect_mismatch!("sphere(1) & 2;");
        expect_mismatch!("true | false;");
        expect_mismatch!("sphere(1) - 2;");
        expect_mismatch!("2 - sphere(1);");
        expect_mismatch!("sphere(1) || sphere(2);");
        check("let a: solid = sphere(1) | sphere(2) & box(1, 2, 3) - sphere(1); export a;")
    }

    #[test]
    fn type_error_for_misused_box() {
        expect_err!(
            "box(1, 2);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 3,
                given: 2
            }
        );
        expect_mismatch!("box(1, 2, true);");
        expect_mismatch!("let a: number = box(1, 2, 3);");
        expect_mismatch!("box(1, 2, 3) + box(1, 2, 3);");
    }

    #[test]
    fn supports_struct_instantiation() -> Result<(), TypeCheckError> {
        check(&format!("{POINT} let p = P {{ x: 1, y: true }};"))
    }

    #[test]
    fn supports_struct_access() -> Result<(), TypeCheckError> {
        check(&format!(
            "{POINT} let p = P {{ x: 1, y: true }}; let a: number = p.x; let b: bool = p.y;"
        ))
    }

    #[test]
    fn supports_struct_field_assignment() -> Result<(), TypeCheckError> {
        check(&format!(
            "{POINT} let p = P {{ x: 1, y: true }}; p.x = 5; p.y = false;"
        ))
    }

    #[test]
    fn supports_struct_access_in_condition() -> Result<(), TypeCheckError> {
        check(&format!(
            "{POINT} let p = P {{ x: 1, y: true }}; if p.y {{ p.x = 2; }}"
        ))
    }

    #[test]
    fn struct_access_has_field_type() {
        let program = checked(&format!(
            "{POINT} let p = P {{ x: 1, y: true }}; let a = p.y;"
        ));
        let StatementOrExpression::Statement(statement) = &program.block.children[2] else {
            panic!("expected statement");
        };
        let Statement::Declaration(declaration) = statement.as_ref() else {
            panic!("expected declaration");
        };
        assert_eq!(declaration.ident_type, Some(Type::Boolean));
    }

    #[test]
    fn functions_can_be_called_before_definition() -> Result<(), TypeCheckError> {
        check(
            "def g(p: P): number { f(p) } def f(p: P): number { p.a } struct P { a: number, } g(P { a: 1 });",
        )
    }

    #[test]
    fn mutually_recursive_functions() -> Result<(), TypeCheckError> {
        check(
            "def even(n: number): bool { if n == 0 { return true; } return odd(n - 1); }              def odd(n: number): bool { if n == 0 { return false; } return even(n - 1); }",
        )
    }

    #[test]
    fn type_error_for_bad_argument_to_function_defined_later() {
        expect_mismatch!("def g(): number { f(1) } def f(a: bool): number { 1 }");
    }

    #[test]
    fn unknown_field_type_error_points_at_type() {
        let source = "struct B { c: Missing, }";
        let error = check(source).unwrap_err();
        assert!(matches!(&error.kind, TypeCheckErrorKind::UnknownType(name) if name == "Missing"));
        assert_eq!(
            error.span.start.col as usize,
            source.find("Missing").unwrap()
        );
    }

    #[test]
    fn type_error_for_struct_field_mismatch() {
        expect_err!(
            format!("{POINT} let p = P {{ x: true, y: true }};"),
            TypeCheckErrorKind::TypeMismatch {
                ref expected,
                ref got,
            } if **expected == Type::Number && **got == Type::Boolean
        );
    }

    #[test]
    fn type_error_for_unknown_field_in_instantiation() {
        expect_err!(
            format!("{POINT} let p = P {{ x: 1, z: 2 }};"),
            TypeCheckErrorKind::NoSuchField { ref field_name, .. } if field_name == "z"
        );
    }

    #[test]
    fn type_error_for_missing_field_in_instantiation() {
        expect_err!(
            format!("{POINT} let p = P {{ x: 1 }};"),
            TypeCheckErrorKind::MissingField { ref field_name, .. } if field_name == "y"
        );
    }

    #[test]
    fn type_error_for_unknown_field_in_access() {
        expect_err!(
            format!("{POINT} let p = P {{ x: 1, y: true }}; p.z;"),
            TypeCheckErrorKind::NoSuchField { ref field_name, .. } if field_name == "z"
        );
    }

    #[test]
    fn type_error_for_struct_field_assignment_mismatch() {
        expect_mismatch!(format!("{POINT} let p = P {{ x: 1, y: true }}; p.y = 1;"));
    }

    #[test]
    fn type_error_for_instantiating_non_struct() {
        expect_err!(
            "let a = 1; let p = (a { x: 1 });",
            TypeCheckErrorKind::NotAStruct(_)
        );
    }

    #[test]
    fn type_error_for_unknown_struct() {
        expect_err!(
            "let p = Q { x: 1 };",
            TypeCheckErrorKind::IdentifierNotFound(ref name) if name == "Q"
        );
    }

    #[test]
    fn type_error_for_accessing_field_of_non_struct() {
        expect_err!("let a = 1; a.x;", TypeCheckErrorKind::NotAStruct(_));
    }

    #[test]
    fn type_error_for_duplicate_struct_definition() {
        expect_err!(
            format!("{POINT} {POINT}"),
            TypeCheckErrorKind::DuplicateIdentifiers(_)
        );
    }

    #[test]
    fn type_error_for_duplicate_enum_variant() {
        expect_err!(
            "enum Color { Red, Green, Red }",
            TypeCheckErrorKind::DuplicateIdentifiers(_)
        );
    }

    #[test]
    fn type_error_for_self_referential_struct() {
        expect_err!(
            "struct N { v: number, next: N }",
            TypeCheckErrorKind::RecursiveStruct(ref name) if name == "N"
        );
    }

    #[test]
    fn supports_forward_referenced_struct_by_value() -> Result<(), TypeCheckError> {
        check(
            "struct A { b: B, } struct B { c: C, } struct C { x: number, }              let c = C { x: 1 }; let b = B { c: c }; let a = A { b: b }; let x: number = a.b.c.x;",
        )
    }

    #[test]
    fn supports_forward_referenced_enum_field() -> Result<(), TypeCheckError> {
        check("struct S { k: K, } enum K { One, Two, } let s = S { k: K::Two };")
    }

    #[test]
    fn type_error_for_mutually_recursive_structs() {
        for source in [
            "struct A { b: B, } struct B { a: A, }",
            "struct A { b: B, } struct B { c: C, } struct C { a: A, }",
        ] {
            expect_err!(source, TypeCheckErrorKind::RecursiveStruct(_));
        }
    }

    const COLOR: &str = "enum Color { Red, Green, Blue, } enum Shape { Circle, Square, }";

    #[test]
    fn supports_matching_on_enum() -> Result<(), TypeCheckError> {
        check(&format!(
            "{COLOR} let c = Color::Red; match c {{ Color::Red => 1; Color::Green => 2; Color::Blue => 3; }};"
        ))
    }

    #[test]
    fn supports_matching_on_int() -> Result<(), TypeCheckError> {
        check("let a: number = 1; match a { 1 => 1; 2 => { let b = a; } };")
    }

    #[test]
    fn type_error_for_match_case_of_wrong_type() {
        expect_mismatch!("let a: number = 1; match a { true => 1; };");
        expect_mismatch!("let a = true; match a { 1 => 1; };");
        expect_mismatch!(format!(
            "{COLOR} let c = Color::Red; match c {{ 1 => 1; }};"
        ));
        expect_mismatch!(format!(
            "{COLOR} let c = Color::Red; match c {{ Color::Red => 1; Shape::Circle => 2; }};"
        ));
    }

    #[test]
    fn type_error_for_unknown_variant_in_match_case() {
        expect_err!(
            format!("{COLOR} let c = Color::Red; match c {{ Color::Purple => 1; }};"),
            TypeCheckErrorKind::NoSuchVariant { .. }
        );
    }

    #[test]
    fn type_error_for_error_inside_match_case_block() {
        expect_mismatch!("let a: number = 1; match a { 1 => { let b: bool = 1; } };");
    }

    #[test]
    fn type_error_for_non_exhaustive_enum_match() {
        expect_err!(
            format!(
                "{COLOR} let c = Color::Red; match c {{ Color::Red => 1; Color::Green => 2; }};"
            ),
            TypeCheckErrorKind::NonExhaustiveMatch { ref missing, .. } if missing == &["Blue"]
        );
    }

    #[test]
    fn supports_catch_all_making_enum_match_exhaustive() -> Result<(), TypeCheckError> {
        check(&format!(
            "{COLOR} let c = Color::Red; match c {{ Color::Red => 1; _ => 2; }};"
        ))
    }

    #[test]
    fn supports_match_with_only_catch_all() -> Result<(), TypeCheckError> {
        check(&format!(
            "{COLOR} let c = Color::Red; match c {{ _ => 1; }};"
        ))
    }

    #[test]
    fn type_error_for_error_inside_catch_all_block() {
        expect_mismatch!("let a: number = 1; match a { 1 => 1; _ => { let b: bool = 1; } };");
    }

    #[test]
    fn type_error_for_wrong_case_type_before_catch_all() {
        expect_mismatch!("let a: number = 1; match a { true => 1; _ => 2; };");
    }
}
