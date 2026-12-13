use crate::{
    ast::{BinaryOp, Expression, ExpressionKind, Program, Statement, UnaryOp},
    error::At,
    type_check::{
        FunctionType, Type, TypeCheckError, TypeCheckErrorKind, TypeScope, infer_type::unify,
    },
    types::{IntType, Span},
};

pub fn check_types(program: &mut Program) -> Result<(), TypeCheckError> {
    let mut type_scope = TypeScope::default();

    program.block.check_types(&mut type_scope)?;
    program.block.children.extend(
        type_scope
            .take_function_instances()
            .map(|def| Statement::FunctionDefinition(def).into()),
    );
    program.block.resolve_types(&type_scope);

    Ok(())
}

pub fn check_types_expression<'s>(
    expression: &'s mut Expression,
    type_scope: &mut TypeScope,
) -> Result<&'s Type, TypeCheckError> {
    check_types_expression_expecting(expression, None, type_scope)
}

pub fn check_types_expression_expecting<'s>(
    expression: &'s mut Expression,
    expected: Option<&Type>,
    type_scope: &mut TypeScope,
) -> Result<&'s Type, TypeCheckError> {
    let span = expression.span;
    let t = match &mut expression.kind {
        ExpressionKind::Variable { name, binding } => {
            let id = type_scope
                .find(name)
                .ok_or_else(|| TypeCheckErrorKind::IdentifierNotFound(name.clone()).at(span))?;
            *binding = Some(id);
            Ok(type_scope.binding(id).clone())
        }
        ExpressionKind::Atom(atom_type) => Ok(Type::from(&*atom_type)),
        ExpressionKind::Binary(op, lhs, rhs) => check_binary(*op, lhs, rhs, type_scope),
        ExpressionKind::Unary(UnaryOp::Not, inner) => {
            check_types_expression(inner, type_scope)?;
            Ok(Type::Boolean)
        }
        ExpressionKind::Unary(UnaryOp::AddressOf, inner) => {
            Ok(check_types_expression(inner, type_scope)?
                .clone()
                .pointer_to())
        }
        ExpressionKind::Unary(UnaryOp::Deref, inner) => {
            let inner_span = inner.span;
            match check_types_expression(inner, type_scope)? {
                Type::Pointer(pointee) => Ok(type_scope.expand(pointee).into_owned()),
                other => Err(TypeCheckErrorKind::NotDerefable(other.clone()).at(inner_span)),
            }
        }
        ExpressionKind::Unary(UnaryOp::Negate, inner) => {
            Ok(match check_types_expression(inner, type_scope)? {
                Type::Int(t) => Type::Int(t.negated()),
                t => t.clone(),
            })
        }
        ExpressionKind::Postfix(_, inner) => check_types_expression(inner, type_scope).cloned(),
        ExpressionKind::FunctionCall(function_name, given_args) => {
            check_function_call(span, function_name, given_args, expected, type_scope)
        }
        ExpressionKind::Index(lhs, rhs) => check_index(span, lhs, rhs, type_scope),
        ExpressionKind::Cast(lhs, casted_type) => check_cast(span, lhs, casted_type, type_scope),
        ExpressionKind::SizeOf(sized_type) => {
            type_scope.resolve_in_place(sized_type)?;
            Ok(Type::Int(IntType::Coercible))
        }
        ExpressionKind::StructInstantiation {
            struct_type_name,
            concrete_generics,
            fields,
        } => check_struct_instantiation(
            span,
            struct_type_name,
            concrete_generics,
            fields,
            type_scope,
        ),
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

    if let Some((struct_type, span)) = [(lhs_type, lhs_span), (rhs_type, rhs_span)]
        .into_iter()
        .find(|(t, _)| matches!(t, Type::Struct(_)))
    {
        return Err(
            TypeCheckErrorKind::mismatch(Type::Int(IntType::I64), struct_type.clone()).at(span),
        );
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
    function_name: &mut String,
    given_args: &mut [Expression],
    expected_return: Option<&Type>,
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    let given_types = given_args
        .iter_mut()
        .map(|a| check_types_expression(a, type_scope).cloned())
        .collect::<Result<Vec<_>, _>>()?;

    let Some(id) = type_scope.find(function_name) else {
        return Ok(Type::Unknown);
    };
    let Type::Function(function_type) = type_scope.binding(id) else {
        return Err(TypeCheckErrorKind::NotCallableIdentifer(function_name.clone()).at(span));
    };
    if given_args.len() != function_type.args.len() {
        return Err(TypeCheckErrorKind::IncorrectNumberOfArgs {
            expected: function_type.args.len(),
            given: given_args.len(),
        }
        .at(span));
    }

    let function_type = if let Some(template) = type_scope.generic_template(id) {
        let concrete = infer_generics(
            &template.signature.generics,
            &function_type.args,
            &given_types,
            expected_return.map(|e| (&function_type.return_type, e)),
        )
        .map_err(|e| e.at(span))?;
        let (instance_name, instance_type) = type_scope.instantiate_function(id, &concrete)?;
        *function_name = instance_name;
        instance_type
    } else if let Some(def) = type_scope.generic_extern(id) {
        let concrete = infer_generics(
            &def.signature.generics,
            &function_type.args,
            &given_types,
            expected_return.map(|e| (&function_type.return_type, e)),
        )
        .map_err(|e| e.at(span))?;
        type_scope.instantiate_extern(def, &concrete)?
    } else {
        FunctionType::clone(function_type)
    };

    given_args
        .iter()
        .zip(given_types)
        .zip(&function_type.args)
        .try_for_each(|((given, got), expected)| expect_type(given, expected, &got, type_scope))?;
    Ok(function_type.return_type)
}

fn infer_generics(
    generics: &[String],
    args: &[Type],
    given_types: &[Type],
    return_types: Option<(&Type, &Type)>,
) -> Result<Vec<Type>, TypeCheckErrorKind> {
    let mut bound = vec![None; generics.len()];
    for (expected, got) in args.iter().zip(given_types).chain(return_types) {
        bind_generics(expected, got, generics, &mut bound);
    }
    bound
        .into_iter()
        .zip(generics)
        .map(|(t, name)| match t {
            Some(Type::Int(t)) if t.is_coercible() => Ok(Type::Int(IntType::I64)),
            Some(t) => Ok(t),
            None => Err(TypeCheckErrorKind::CannotInferGeneric(name.clone())),
        })
        .collect()
}

/// Infers concrete types for `generics` by matching a parameter type (`expected`) against the
/// argument's type (`got`), through pointers and struct type arguments. A generic only bound to
/// a coercible literal is overwritten by a later, more specific binding.
fn bind_generics(expected: &Type, got: &Type, generics: &[String], bound: &mut [Option<Type>]) {
    match (expected, got) {
        (Type::Named { name, .. }, _) if let Some(i) = generics.iter().position(|g| g == name) => {
            if bound[i].is_none() || matches!(bound[i], Some(Type::Int(t)) if t.is_coercible()) {
                bound[i] = Some(got.clone());
            }
        }
        (Type::Pointer(e), Type::Pointer(g)) => bind_generics(e, g, generics, bound),
        (
            Type::Named {
                name,
                concrete_generics,
                ..
            },
            _,
        ) if let Some((got_name, got_generics)) = name_with_generics(got)
            && name == got_name =>
        {
            for (e, g) in concrete_generics.iter().zip(got_generics) {
                bind_generics(e, g, generics, bound);
            }
        }
        _ => {}
    }
}

fn name_with_generics(t: &Type) -> Option<(&str, &[Type])> {
    match t {
        Type::Named {
            name,
            concrete_generics,
            ..
        } => Some((name, concrete_generics)),
        Type::Struct(def) => Some((&def.name, &def.concrete_generics)),
        _ => None,
    }
}

pub fn check_index(
    span: Span,
    lhs: &mut Expression,
    rhs: &mut Expression,
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    let lhs_span = lhs.span;
    let lhs_type = check_types_expression(lhs, type_scope)?;
    let rhs_type = check_types_expression(rhs, type_scope)?;

    // LHS must be a pointer
    let element_type = match lhs_type {
        Type::Pointer(t) => type_scope.expand(t).into_owned(),
        Type::Unknown => {
            return Err(TypeCheckErrorKind::NotIndexable(Type::Unknown).at(lhs_span));
        }
        other => {
            return Err(
                TypeCheckErrorKind::mismatch(Type::Unknown.pointer_to(), other.clone()).at(span),
            );
        }
    };

    // RHS must come down to a number
    if *rhs_type != Type::Unknown && !rhs_type.is_number_type() {
        return Err(
            TypeCheckErrorKind::mismatch(Type::Int(IntType::I64), rhs_type.clone()).at(span),
        );
    }

    Ok(element_type)
}

pub fn check_cast(
    span: Span,
    lhs: &mut Expression,
    casted_type: &mut Type,
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    let lhs_type = check_types_expression(lhs, type_scope)?;
    type_scope.resolve_in_place(casted_type)?;
    if let Some(err) = TypeCheckErrorKind::signed_into_unsigned(casted_type, lhs_type) {
        return Err(err.at(span));
    }
    if lhs_type.castable(casted_type) {
        Ok(casted_type.clone())
    } else {
        Err(TypeCheckErrorKind::Uncastable {
            lhs_type: Box::new(lhs_type.clone()),
            casted_type: Box::new(casted_type.clone()),
        }
        .at(span))
    }
}

pub fn check_struct_instantiation(
    span: Span,
    struct_type_name: &str,
    concrete_generics: &[Type],
    fields: &mut [(String, Expression)],
    type_scope: &mut TypeScope,
) -> Result<Type, TypeCheckError> {
    match type_scope.lookup(struct_type_name) {
        Some(Type::Struct(_)) => {
            let struct_type = Type::Named {
                name: struct_type_name.to_string(),
                concrete_generics: concrete_generics.to_vec(),
                span,
            };
            let Type::Struct(struct_def) = type_scope.resolve(&struct_type)?.into_owned() else {
                unreachable!()
            };
            for (field_name, field_expr) in fields.iter_mut() {
                let Some(field) = struct_def.fields.iter().find(|f| f.name == *field_name) else {
                    return Err(TypeCheckErrorKind::NoSuchField {
                        struct_type: struct_def.clone(),
                        field_name: field_name.clone(),
                    }
                    .at(field_expr.span));
                };

                let got = check_types_expression(field_expr, type_scope)?.clone();
                expect_type(field_expr, &field.ftype, &got, type_scope)?;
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
    type_scope: &mut TypeScope,
) -> Result<(), TypeCheckError> {
    match (expected, got) {
        _ if expected == got => Ok(()),
        (Type::Unknown, _) | (_, Type::Unknown) | (Type::Pointer(_), Type::Null) => Ok(()),
        (Type::Int(to), Type::Int(from)) if from.widens_to(*to) => Ok(()),
        (Type::Int(to), Type::Int(from)) if from.coerces_to(*to) => {
            narrow_expression(expression, expected, type_scope);
            Ok(())
        }
        (Type::Pointer(to), Type::Pointer(from))
            if let (Type::Int(to), Type::Int(from)) = (&**to, &**from)
                && from.coerces_to(*to) =>
        {
            narrow_expression(expression, expected, type_scope);
            Ok(())
        }
        _ => Err(TypeCheckErrorKind::mismatch(expected.clone(), got.clone()).at(expression.span)),
    }
}

pub fn narrow_expression(expression: &Expression, t: &Type, type_scope: &mut TypeScope) {
    match &expression.kind {
        ExpressionKind::Variable { name, .. } => type_scope.narrow(name, t.clone()),
        ExpressionKind::Binary(_, lhs, rhs) => {
            narrow_expression(lhs, t, type_scope);
            narrow_expression(rhs, t, type_scope);
        }
        ExpressionKind::Unary(UnaryOp::AddressOf, inner) => {
            if let Type::Pointer(pointee) = t {
                narrow_expression(inner, pointee, type_scope);
            }
        }
        ExpressionKind::Unary(_, inner) | ExpressionKind::Postfix(_, inner) => {
            narrow_expression(inner, t, type_scope);
        }
        _ => {}
    }
}

#[cfg(test)]
mod test {
    use crate::{
        ast::{Program, Statement, StatementOrExpression},
        lex::lex,
        parse::parse,
        type_check::{Type, TypeCheckError, TypeCheckErrorKind, check_types},
        types::IntType,
    };

    const POINT: &str = "struct P { x: u32, y: bool }";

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

    macro_rules! expect_signed_into_unsigned {
        ($source:expr) => {
            expect_err!($source, TypeCheckErrorKind::SignedIntoUnsigned(_))
        };
    }

    #[test]
    fn supports_coercing_literal_assignments() -> Result<(), TypeCheckError> {
        check("let a: u32 = 1;")
    }

    #[test]
    fn type_error_for_negative_literal_as_unsigned_arg() {
        expect_signed_into_unsigned!("def add(a: u32, b: u64): u32 {a} add(1, -2);");
        expect_signed_into_unsigned!("def add(a: u32, b: u64): u32 {a} add(-1, 2);");
    }

    #[test]
    fn type_error_for_negative_coerced_variable_as_unsigned_arg() {
        expect_signed_into_unsigned!("def f(a: u32): u32 {a} let a = -1; f(a);");
        expect_signed_into_unsigned!("def f(a: u32): u32 {a} let a = 1; a = -1; f(a);");
    }

    #[test]
    fn type_error_for_negative_literal_assigned_to_unsigned() {
        expect_signed_into_unsigned!("let a: u32 = -1;");
    }

    #[test]
    fn type_error_for_casting_negative_literal_to_unsigned() {
        expect_signed_into_unsigned!("let a = -2 as u32;");
        expect_signed_into_unsigned!("let a = -2 as u8;");
    }

    #[test]
    fn supports_casting_negative_literal_to_signed() -> Result<(), TypeCheckError> {
        check("let a = -2 as i32; let b = -2 as i64;")
    }

    #[test]
    fn supports_negative_literal_as_signed_arg() -> Result<(), TypeCheckError> {
        check("def f(a: i32, b: i64): i32 {a} let c = -3; f(-1, c); let d: i32 = -1;")
    }

    #[test]
    fn supports_upcasting_u8_to_u32() -> Result<(), TypeCheckError> {
        check("let a: u8 = 1; let b: u32 = a;")
    }

    #[test]
    fn supports_upcasting_u8_to_u64() -> Result<(), TypeCheckError> {
        check("let a: u8 = 1; let b: u64 = a;")
    }

    #[test]
    fn supports_upcasting_u32_to_u64() -> Result<(), TypeCheckError> {
        check("let a: u32 = 1; let b: u64 = a;")
    }

    #[test]
    fn supports_upcasting_in_assignment() -> Result<(), TypeCheckError> {
        check("let a: u8 = 1; let b: u64 = 2; b = a;")
    }

    #[test]
    fn supports_upcasting_function_arg() -> Result<(), TypeCheckError> {
        check("def f (x: u64) {} let a: u8 = 1; f(a);")
    }

    #[test]
    fn supports_upcasting_return() -> Result<(), TypeCheckError> {
        check("def f (a: u8): u32 { a }")
    }

    #[test]
    fn type_error_for_downcasting_u64_to_u32() {
        expect_mismatch!("let a: u64 = 1; let b: u32 = a;");
    }

    #[test]
    fn supports_upcasting_u32_to_i64() -> Result<(), TypeCheckError> {
        check("let a: u32 = 1; let b: i64 = a;")
    }

    #[test]
    fn supports_upcasting_u8_to_i32() -> Result<(), TypeCheckError> {
        check("let a: u8 = 1; let b: i32 = a;")
    }

    #[test]
    fn type_error_for_u32_to_i32() {
        expect_mismatch!("let a: u32 = 1; let b: i32 = a;");
    }

    #[test]
    fn type_error_for_i32_to_u64() {
        expect_mismatch!("let a: i32 = 1; let b: u64 = a;");
    }

    #[test]
    fn type_error_for_incorrect_function_arg() {
        expect_mismatch!(
            "def add (a: u32, b: u32): u32 {a + b} let a: i32 = 1; let b: u32 = 2; add(a,b);"
        );
    }

    #[test]
    fn type_error_for_coerced_variable_used_as_arg_then_assigned_to_different_type() {
        expect_mismatch!(
            "def add (a: u32, b: u32): u32 {a + b} let a = 6; let b = 9; add(a, b); let c: i32 = a;"
        );
    }

    #[test]
    fn type_error_for_coerced_variable_assigned_then_used_as_arg_of_different_type() {
        expect_mismatch!(
            "def add (a: u32, b: u32): u32 {a + b} let a = 6; let b = 9; let c: i32 = a; add(a, b);"
        );
    }

    #[test]
    fn supports_boolean_declaration() -> Result<(), TypeCheckError> {
        check("let a: bool = true; let b: bool = false; let c: bool = a;")
    }

    #[test]
    fn type_error_for_boolean_assigned_to_number() {
        expect_mismatch!("let a: u32 = true;");
    }

    #[test]
    fn type_error_for_number_assigned_to_boolean() {
        expect_mismatch!("let a: bool = 1;");
    }

    #[test]
    fn type_error_for_boolean_function_arg() {
        expect_mismatch!("def f (a: u32): u32 {a} f(true);");
    }

    #[test]
    fn supports_comparison_assigned_to_boolean() -> Result<(), TypeCheckError> {
        check("let a: i32 = 1; let b: bool = a < 2;")
    }

    #[test]
    fn supports_using_function_params_in_body() -> Result<(), TypeCheckError> {
        check("def f (arr: *i32, i: i32): i32 { let x = arr[i]; x }")
    }

    #[test]
    fn supports_untyped_char_variable_as_char_arg() -> Result<(), TypeCheckError> {
        check("def f(c: char) {} let c = 'c'; f(c);")
    }

    #[test]
    fn untyped_char_declaration_is_char() {
        let program = checked("let c = 'c';");

        let StatementOrExpression::Statement(statement) = &program.block.children[0] else {
            panic!("expected a statement");
        };
        let Statement::Declaration(declaration) = statement.as_ref() else {
            panic!("expected a declaration");
        };
        assert_eq!(declaration.ident_type, Some(Type::Char));
    }

    #[test]
    fn shadowed_declaration_keeps_its_own_type() {
        assert_eq!(
            for_loop_variable_type("let i: bool = true; for i in 0..10 { let j: i32 = i; }"),
            Some(Type::Int(IntType::I32))
        );
    }

    #[test]
    fn range_variable_narrows_to_end_bound_type() {
        assert_eq!(
            for_loop_variable_type("let h: i64 = 3; for i in 0..h { }"),
            Some(Type::Int(IntType::I64))
        );
        assert_eq!(
            for_loop_variable_type("for i in 0..10 as i32 { }"),
            Some(Type::Int(IntType::I32))
        );
    }

    #[test]
    fn range_variable_keeps_explicit_start_type() {
        assert_eq!(
            for_loop_variable_type("for i in 0 as u8..10 as i64 { }"),
            Some(Type::Int(IntType::U8))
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
        expect_mismatch!("let a: u32 = 1; while true { let b: i32 = a; }");
    }

    #[test]
    fn cast_allows_assignment_of_different_type() -> Result<(), TypeCheckError> {
        check("let a: u32 = 1; let b: i32 = 2; a = b as u32;")
    }

    #[test]
    fn type_error_for_uncastable_types() {
        expect_err!(
            "let a: i64 = 1; let b: bool = a as bool;",
            TypeCheckErrorKind::Uncastable { .. }
        );
    }

    #[test]
    fn type_error_for_mismatched_assignment() {
        expect_mismatch!("let a: u32 = 1; let b: i32 = 2; a = b;");
    }

    #[test]
    fn supports_indexing_with_unknown_type() -> Result<(), TypeCheckError> {
        check("def f (s: *char) { let i = ftell(0); s[i] = 'a'; }")
    }

    #[test]
    fn type_error_for_indexing_unknown_type() {
        expect_err!(
            "let p = calloc(4, 1); p[1] = 'a';",
            TypeCheckErrorKind::NotIndexable(Type::Unknown)
        );
    }

    #[test]
    fn type_error_for_number_stored_in_bool_pointer() {
        expect_mismatch!("def f (flags: *bool) { flags[0] = 300; }");
    }

    #[test]
    fn supports_return_matching_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: u32): u32 { return a; }")
    }

    #[test]
    fn supports_implicit_return_matching_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: i32, b: i32): i32 { a + b }")
    }

    #[test]
    fn supports_literal_return_coercing_to_declared_return_type() -> Result<(), TypeCheckError> {
        check("def one (): u64 { 1 }")
    }

    #[test]
    fn supports_multiple_returns_matching_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: u32, b: u32): u32 { return a; return b; }")
    }

    #[test]
    fn type_error_for_return_not_matching_declared_return_type() {
        expect_mismatch!("def f (a: i32): u32 { return a; }");
    }

    #[test]
    fn type_error_for_implicit_return_not_matching_declared_return_type() {
        expect_mismatch!("def f (a: u32): bool { a }");
    }

    #[test]
    fn type_error_for_number_literal_returned_from_bool_function() {
        expect_mismatch!("def f (): bool { 1 }");
    }

    #[test]
    fn type_error_for_nested_return_not_matching_declared_return_type() {
        expect_mismatch!("def f (a: i32): u32 { if true { return a; } return 1; }");
    }

    #[test]
    fn type_error_for_empty_body_with_declared_return_type() {
        assert!(check("def f (): u32 { }").is_err());
    }

    #[test]
    fn type_error_for_missing_return_with_declared_return_type() {
        assert!(check("def f (a: u32): u32 { let b = a + 1; }").is_err());
    }

    #[test]
    fn type_error_for_empty_return_with_declared_return_type() {
        assert!(check("def f (): bool { return; }").is_err());
    }

    #[test]
    fn supports_missing_return_without_declared_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: u32) { let b = a + 1; }")
    }

    #[test]
    fn type_error_for_value_returned_from_function_without_return_type() {
        expect_err!(
            "def f (a: u32) { return a; }",
            TypeCheckErrorKind::TypeMismatch { ref expected, .. } if **expected == Type::Unit
        );
    }

    #[test]
    fn type_error_for_implicit_return_from_function_without_return_type() {
        expect_err!(
            "def f (a: u32) { a }",
            TypeCheckErrorKind::TypeMismatch { ref expected, .. } if **expected == Type::Unit
        );
    }

    #[test]
    fn supports_empty_return_from_function_without_return_type() -> Result<(), TypeCheckError> {
        check("def f (a: u32) { if a > 1 { return; } }")
    }

    #[test]
    fn type_error_for_unit_function_result_assigned_to_number() {
        expect_err!(
            "def f () { } let a: u32 = f();",
            TypeCheckErrorKind::TypeMismatch { ref got, .. } if **got == Type::Unit
        );
    }

    #[test]
    fn supports_expression_range_bounds() -> Result<(), TypeCheckError> {
        check("let k: u32 = 3; for i in -k..=k * 2 { }")
    }

    #[test]
    fn type_error_for_non_number_range_bounds() {
        expect_err!(
            "for i in true..10 { }",
            TypeCheckErrorKind::TypeMismatch { ref got, .. } if **got == Type::Boolean
        );
        expect_err!(
            "for i in 0..'a' { }",
            TypeCheckErrorKind::TypeMismatch { ref got, .. } if **got == Type::Char
        );
    }

    #[test]
    fn supports_correct_number_of_args() -> Result<(), TypeCheckError> {
        check("def add (a: u32, b: u32): u32 {a + b} add(1, 2);")
    }

    #[test]
    fn supports_calling_zero_arg_function_with_no_args() -> Result<(), TypeCheckError> {
        check("def f () {} f();")
    }

    #[test]
    fn supports_calling_declared_extern() -> Result<(), TypeCheckError> {
        check("extern def puts(s: *char): i32; let n: i32 = puts(\"hi\");")
    }

    #[test]
    fn infers_generic_extern_from_expected_type() {
        let program = checked("extern def malloc<T>(n: u64): *T; let p: *i32 = malloc(4);");
        let StatementOrExpression::Statement(statement) = &program.block.children[1] else {
            panic!("expected declaration");
        };
        let Statement::Declaration(declaration) = statement.as_ref() else {
            panic!("expected declaration");
        };
        assert_eq!(
            *declaration.value.etype(),
            Type::Int(IntType::I32).pointer_to()
        );
    }

    #[test]
    fn generic_extern_keeps_its_name() {
        let program = checked("extern def malloc<T>(n: u64): *T; let p: *i32 = malloc(4);");
        assert!(program.to_string().contains("malloc(4)"), "{program}");
    }

    #[test]
    fn type_error_for_uninferable_generic_extern() {
        expect_err!(
            "extern def malloc<T>(n: u64): *T; malloc(4);",
            TypeCheckErrorKind::CannotInferGeneric(_)
        );
    }

    #[test]
    fn type_error_for_bad_argument_to_extern_declared_later() {
        expect_mismatch!("let p: *char = puts(\"hi\"); extern def puts(s: *char): i32;");
    }

    #[test]
    fn type_error_for_wrong_number_of_extern_args() {
        expect_err!(
            "extern def puts(s: *char): i32; puts();",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 1,
                given: 0
            }
        );
    }

    #[test]
    fn type_error_for_misused_extern_return_type() {
        expect_mismatch!("extern def puts(s: *char): i32; let p: *char = puts(\"hi\");");
    }

    #[test]
    fn type_error_for_too_few_args() {
        expect_err!(
            "def add (a: u32, b: u32): u32 {a + b} add(1);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 2,
                given: 1
            }
        );
    }

    #[test]
    fn type_error_for_too_many_args() {
        expect_err!(
            "def add (a: u32, b: u32): u32 {a + b} add(1, 2, 3);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 2,
                given: 3
            }
        );
    }

    #[test]
    fn type_error_for_no_args_to_function_with_params() {
        expect_err!(
            "def f (a: u32) {} f();",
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
            "def add (a: u32, b: u32): u32 {a + b} let x: u32 = add(add(1), 2);",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 2,
                given: 1
            }
        );
    }

    #[test]
    fn type_error_for_incorrect_number_of_args_inside_function_body() {
        expect_err!(
            "def f (a: u32): u32 {a} def g (): u32 { f(1, 2) }",
            TypeCheckErrorKind::IncorrectNumberOfArgs {
                expected: 1,
                given: 2
            }
        );
    }

    #[test]
    fn supports_any_number_of_args_to_extern() -> Result<(), TypeCheckError> {
        check("printf(\"%d\"); printf(\"%d %d\", 1, 2);")
    }

    #[test]
    fn supports_struct_instantiation() -> Result<(), TypeCheckError> {
        check(&format!("{POINT} let p = P {{ x: 1, y: true }};"))
    }

    #[test]
    fn supports_struct_access() -> Result<(), TypeCheckError> {
        check(&format!(
            "{POINT} let p = P {{ x: 1, y: true }}; let a: u32 = p.x; let b: bool = p.y;"
        ))
    }

    #[test]
    fn supports_struct_field_assignment() -> Result<(), TypeCheckError> {
        check(&format!(
            "{POINT} let p = P {{ x: 1, y: true }}; p.x = 5; p.y = false;"
        ))
    }

    #[test]
    fn supports_struct_field_upcasting() -> Result<(), TypeCheckError> {
        check("struct P { x: u64 } let a: u8 = 1; let p = P { x: a };")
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
            "def g(p: P): i64 { f(p) } def f(p: P): i64 { p.a } struct P { a: i64, } g(P { a: 1 });",
        )
    }

    #[test]
    fn mutually_recursive_functions() -> Result<(), TypeCheckError> {
        check(
            "def even(n: i64): bool { if n == 0 { return true; } return odd(n - 1); }              def odd(n: i64): bool { if n == 0 { return false; } return even(n - 1); }",
        )
    }

    #[test]
    fn type_error_for_bad_argument_to_function_defined_later() {
        expect_mismatch!("def g(): i64 { f(1) } def f(a: bool): i64 { 1 }");
    }

    #[test]
    fn unknown_generic_argument_error_points_at_argument() {
        let source = "struct N<T> { v: T, } struct B { c: *N<Missing>, }";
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
            } if **expected == Type::Int(IntType::U32) && **got == Type::Boolean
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
    fn type_error_for_accessing_field_of_pointer_names_the_type() {
        expect_err!(
            format!("{POINT} let s = P {{ x: 1, y: true }}; let p = &s; p.x;"),
            TypeCheckErrorKind::NotAStruct(ref name) if name == "*P"
        );
    }

    #[test]
    fn supports_pointer_declaration() -> Result<(), TypeCheckError> {
        check("let x: i64 = 1; let p: *i64 = &x;")
    }

    #[test]
    fn supports_assign_through_pointer() -> Result<(), TypeCheckError> {
        check("let x: i64 = 1; let p = &x; *p = 2; *p += 3;")
    }

    #[test]
    fn supports_assign_through_pointer_to_pointer() -> Result<(), TypeCheckError> {
        check("let x: i64 = 1; let p = &x; let pp = &p; **pp = 2;")
    }

    #[test]
    fn supports_upcasting_through_pointer() -> Result<(), TypeCheckError> {
        check("let x: u64 = 1; let p = &x; let small: u8 = 2; *p = small;")
    }

    #[test]
    fn supports_assign_to_field_through_pointer() -> Result<(), TypeCheckError> {
        check(&format!(
            "{POINT} let s = P {{ x: 1, y: true }}; let p = &s; (*p).x = 5; (*p).y = false;"
        ))
    }

    #[test]
    fn supports_increment_through_pointer() -> Result<(), TypeCheckError> {
        check("let x: i64 = 1; let p = &x; (*p)++;")
    }

    #[test]
    fn supports_passing_address_to_function() -> Result<(), TypeCheckError> {
        check("def inc(p: *i64) { *p = *p + 1; } let x: i64 = 1; inc(&x);")
    }

    #[test]
    fn supports_passing_struct_address_to_function() -> Result<(), TypeCheckError> {
        check(&format!(
            "{POINT} def set(p: *P) {{ (*p).x = 2; }} let s = P {{ x: 1, y: true }}; set(&s);"
        ))
    }

    #[test]
    fn supports_returning_pointer_arg() -> Result<(), TypeCheckError> {
        check("def id(p: *i64): *i64 { return p; } let x: i64 = 1; let q: *i64 = id(&x);")
    }

    #[test]
    fn supports_address_of_untyped_variable() -> Result<(), TypeCheckError> {
        check("def f(p: *i64) {} let x = 1; f(&x);")
    }

    #[test]
    fn type_error_for_mismatched_pointer_declaration() {
        expect_mismatch!("let x: u8 = 1; let p: *i64 = &x;");
        expect_mismatch!("let x: i64 = 1; let p: i64 = &x;");
    }

    #[test]
    fn type_error_for_assign_through_pointer_mismatch() {
        expect_mismatch!("let x: bool = true; let p = &x; *p = 2;");
        expect_mismatch!("let x: i64 = 1; let p = &x; *p = true;");
    }

    #[test]
    fn type_error_for_downcasting_through_pointer() {
        expect_mismatch!("let x: u8 = 1; let p = &x; let big: u64 = 2; *p = big;");
    }

    #[test]
    fn type_error_for_field_through_pointer_mismatch() {
        expect_mismatch!(format!(
            "{POINT} let s = P {{ x: 1, y: true }}; let p = &s; (*p).y = 1;"
        ));
    }

    #[test]
    fn type_error_for_passing_wrong_pointer_type() {
        expect_mismatch!("def f(p: *i64) {} let x: u8 = 1; f(&x);");
        expect_mismatch!("def f(p: *i64) {} let x: i64 = 1; f(x);");
        expect_mismatch!("def f(p: i64) {} let x: i64 = 1; f(&x);");
    }

    #[test]
    fn type_error_for_deref_assign_to_non_pointer() {
        expect_err!(
            "let x: i64 = 1; *x = 2;",
            TypeCheckErrorKind::NotDerefable(_)
        );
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

    const NODE: &str = "struct N { v: i64, next: *N, children: **N }";

    #[test]
    fn supports_self_referential_struct_pointers() -> Result<(), TypeCheckError> {
        check(&format!(
            "{NODE} let b = N {{ v: 2, next: 0 as *N, children: 0 as **N }};              let a = N {{ v: 1, next: &b, children: 0 as **N }};              let x: i64 = (*a.next).v;              let n: N = *a.next;              let c: *N = a.children[0];              (*a.next).next = &a;"
        ))
    }

    #[test]
    fn type_error_for_self_referential_struct_without_pointer() {
        expect_err!(
            "struct N { v: i64, next: N }",
            TypeCheckErrorKind::RecursiveStruct(ref name) if name == "N"
        );
    }

    #[test]
    fn supports_forward_referenced_struct_pointers() -> Result<(), TypeCheckError> {
        check(
            "struct A { b: *B, v: i64, } struct B { a: *A, w: i64, }              let b = B { a: 0 as *A, w: 7 }; let a = A { b: &b, v: 1 };              b.a = &a; let x: i64 = (*(*a.b).a).v + (*a.b).w;",
        )
    }

    #[test]
    fn supports_forward_referenced_struct_by_value() -> Result<(), TypeCheckError> {
        check(
            "struct A { b: B, } struct B { c: C, } struct C { x: i64, }              let c = C { x: 1 }; let b = B { c: c }; let a = A { b: b }; let x: i64 = a.b.c.x;",
        )
    }

    #[test]
    fn supports_forward_referenced_generic_argument_by_value() -> Result<(), TypeCheckError> {
        check(
            "struct M { n: N<B>, } struct N<T> { v: T, } struct B { x: i64, }              def f(m: M): i64 { return m.n.v.x; }",
        )
    }

    #[test]
    fn supports_forward_referenced_enum_field() -> Result<(), TypeCheckError> {
        check("struct S { k: K, } enum K { One, Two, } let s = S { k: K::Two };")
    }

    #[test]
    fn supports_struct_as_generic_argument_behind_pointer() -> Result<(), TypeCheckError> {
        check(
            "struct Cell<T> { value: T, } struct Node { v: i64, items: *Cell<Node>, }              def f(n: Node): i64 { return (*n.items).value.v; }",
        )
    }

    #[test]
    fn type_error_for_mutually_recursive_structs_without_pointer() {
        for source in [
            "struct A { b: B, } struct B { a: A, }",
            "struct A { b: B, } struct B { c: C, } struct C { a: A, }",
            "struct M { n: N<M>, } struct N<T> { v: T, }",
        ] {
            expect_err!(source, TypeCheckErrorKind::RecursiveStruct(_));
        }
    }

    #[test]
    fn type_error_for_unknown_field_through_self_referential_pointer() {
        expect_err!(
            format!("{NODE} let a = N {{ v: 1, next: 0 as *N, children: 0 as **N }}; (*a.next).z;"),
            TypeCheckErrorKind::NoSuchField { ref field_name, .. } if field_name == "z"
        );
    }

    #[test]
    fn type_error_for_assigning_wrong_pointer_to_self_referential_field() {
        expect_mismatch!(format!(
            "{NODE} {POINT} let p = P {{ x: 1, y: true }};              let a = N {{ v: 1, next: 0 as *N, children: 0 as **N }}; a.next = &p;"
        ));
    }

    #[test]
    fn type_error_for_assigning_other_instance_to_generic_self_referential_field() {
        expect_mismatch!(
            "struct L<T> { value: T, next: *L<T>, } let a: *L<u8> = calloc(1, 9); let b: *L<i64> = calloc(1, 16); (*a).next = b;"
        );
    }

    #[test]
    fn supports_comparing_pointer_to_null() -> Result<(), TypeCheckError> {
        check("let p: *u8 = malloc(1); let a = p != null; let b = null == p;")
    }

    #[test]
    fn supports_assigning_null_to_pointer() -> Result<(), TypeCheckError> {
        check("struct N { next: *N, } let n = N { next: null }; let p: *u8 = null; p = null;")
    }

    #[test]
    fn type_error_for_null_as_int() {
        expect_mismatch!("let a: u64 = null;");
        expect_mismatch!("let a: u64 = 1; let b = a == null;");
    }

    #[test]
    fn type_error_for_comparing_pointer_to_number() {
        expect_mismatch!("let p: *u8 = malloc(1); let a = p != 0;");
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
        check("let a: u32 = 1; match a { 1 => 1; 2 => { let b = a; } };")
    }

    #[test]
    fn type_error_for_match_case_of_wrong_type() {
        expect_mismatch!("let a: u32 = 1; match a { true => 1; };");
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
        expect_mismatch!("let a: u32 = 1; match a { 1 => { let b: bool = 1; } };");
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
        expect_mismatch!("let a: u32 = 1; match a { 1 => 1; _ => { let b: bool = 1; } };");
    }

    #[test]
    fn type_error_for_wrong_case_type_before_catch_all() {
        expect_mismatch!("let a: u32 = 1; match a { true => 1; _ => 2; };");
    }
}
