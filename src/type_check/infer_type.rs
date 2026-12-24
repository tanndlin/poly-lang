use crate::{type_check::Type, types::IntType};

pub fn unify<'a>(a: &'a Type, b: &'a Type) -> Option<&'a Type> {
    match (a, b) {
        _ if a == b => Some(a),
        (Type::Int(from), Type::Int(to)) if from.widens_to(*to) => Some(b),
        (Type::Int(_), Type::Int(IntType::Coercible) | Type::Boolean) => Some(a),
        (Type::Int(t), Type::Int(IntType::CoercibleNegative))
            if t.is_signed() && *t != IntType::Coercible =>
        {
            Some(a)
        }
        (Type::Char, Type::Int(t)) if t.is_coercible() => Some(&Type::Char),
        (Type::Function(f), _) if f.return_type == *b => Some(b),
        (Type::Unknown, _) => Some(b),
        _ => None,
    }
}

#[cfg(test)]
mod test {
    use crate::{
        ast::{Statement, StatementOrExpression},
        lex::lex,
        parse::parse,
        type_check::{
            Type, TypeCheckError, TypeCheckErrorKind, TypeScope, check_types,
            check_types_expression,
        },
        types::IntType,
    };

    fn infer_last(code: &str) -> Result<Type, TypeCheckError> {
        let mut program = parse(lex(code, 0).unwrap()).unwrap();
        let mut type_scope = TypeScope::default();
        let (last, rest) = program.block.children.split_last_mut().unwrap();
        for child in rest {
            child.check_types(&mut type_scope)?;
        }
        let StatementOrExpression::Expression(expression) = last else {
            panic!("expected an expression");
        };
        check_types_expression(expression, &mut type_scope).cloned()
    }

    #[test]
    fn infers_type_from_literal() {
        assert_eq!(infer_last("1;").unwrap(), Type::Int(IntType::Coercible));
    }

    #[test]
    fn infers_type_from_variable() {
        assert_eq!(
            infer_last("let a: u32 = 1; a;").unwrap(),
            Type::Int(IntType::U32)
        );
    }

    #[test]
    fn infers_type_from_binary_op_literals() {
        assert_eq!(infer_last("1 + 2;").unwrap(), Type::Int(IntType::Coercible));
    }

    #[test]
    fn infers_type_from_untyped_variable() {
        assert_eq!(
            infer_last("let a = 1; a;").unwrap(),
            Type::Int(IntType::Coercible)
        );
    }

    #[test]
    fn infers_type_from_typed_variable_plus_literal() {
        assert_eq!(
            infer_last("let a: i32 = 1; a + 2;").unwrap(),
            Type::Int(IntType::I32)
        );
    }

    #[test]
    fn infers_type_from_literal_plus_typed_variable() {
        assert_eq!(
            infer_last("let a: u64 = 1; 2 + a;").unwrap(),
            Type::Int(IntType::U64)
        );
    }

    #[test]
    fn infers_type_from_same_typed_variables() {
        assert_eq!(
            infer_last("let a: i64 = 1; let b: i64 = 2; a + b;").unwrap(),
            Type::Int(IntType::I64)
        );
    }

    #[test]
    fn infers_type_from_nested_binary_ops() {
        assert_eq!(
            infer_last("let a: u32 = 1; let b: u32 = 2; a + b * 3;").unwrap(),
            Type::Int(IntType::U32)
        );
    }

    #[test]
    fn infers_upcast_from_u8_plus_u32() {
        assert_eq!(
            infer_last("let a: u8 = 1; let b: u32 = 2; a + b;").unwrap(),
            Type::Int(IntType::U32)
        );
    }

    #[test]
    fn infers_upcast_from_u32_plus_u8() {
        assert_eq!(
            infer_last("let a: u32 = 1; let b: u8 = 2; a + b;").unwrap(),
            Type::Int(IntType::U32)
        );
    }

    #[test]
    fn infers_upcast_from_u8_plus_u64() {
        assert_eq!(
            infer_last("let a: u8 = 1; let b: u64 = 2; a * b;").unwrap(),
            Type::Int(IntType::U64)
        );
    }

    #[test]
    fn infers_upcast_from_u64_plus_u32() {
        assert_eq!(
            infer_last("let a: u64 = 1; let b: u32 = 2; a - b;").unwrap(),
            Type::Int(IntType::U64)
        );
    }

    #[test]
    fn infers_upcast_from_i32_plus_i64() {
        assert_eq!(
            infer_last("let a: i32 = 1; let b: i64 = 2; a + b;").unwrap(),
            Type::Int(IntType::I64)
        );
    }

    #[test]
    fn infers_upcast_from_u32_plus_i64() {
        assert_eq!(
            infer_last("let a: u32 = 1; let b: i64 = 2; a + b;").unwrap(),
            Type::Int(IntType::I64)
        );
    }

    #[test]
    fn infers_upcast_from_i64_plus_u8() {
        assert_eq!(
            infer_last("let a: i64 = 1; let b: u8 = 2; a + b;").unwrap(),
            Type::Int(IntType::I64)
        );
    }

    #[test]
    fn type_error_for_mismatched_variables() {
        let result = infer_last("let a: u32 = 1; let b: i32 = 2; a + b;");
        assert!(
            matches!(
                result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::TypeMismatch { .. },
                    ..
                })
            ),
            "expected TypeMismatch, got {result:?}"
        );
    }

    #[test]
    fn type_error_for_mismatched_nested_binary_ops() {
        let result = infer_last("let a: u64 = 1; let b: i32 = 2; (a + 1) * (b + 2);");
        assert!(
            matches!(
                result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::TypeMismatch { .. },
                    ..
                })
            ),
            "expected TypeMismatch, got {result:?}"
        );
    }

    #[test]
    fn type_error_for_struct_in_binary_op() {
        for code in [
            "struct P { a: i64, } let p = P { a: 1 }; p % p;",
            "struct P { a: i64, } let p = P { a: 1 }; p + f(1);",
            "struct P { a: i64, } let p = P { a: 1 }; p == p;",
        ] {
            let result = infer_last(code);
            assert!(
                matches!(
                    result,
                    Err(TypeCheckError {
                        kind: TypeCheckErrorKind::TypeMismatch { .. },
                        ..
                    })
                ),
                "expected TypeMismatch for {code}, got {result:?}"
            );
        }
    }

    #[test]
    fn struct_as_extern_arg() {
        for code in [
            "struct P { a: i64, } let p = P { a: 1 }; f(1, p);",
            "struct P { a: i64, } let p = P { a: 1 }; f(1, 2, 3, 4, p);",
        ] {
            let result = infer_last(code);
            assert!(result.is_ok(), "{code}: {result:?}");
        }
    }

    #[test]
    fn struct_as_defined_function_arg() {
        let result = infer_last(
            "struct P { a: i64, } def f(p: P): i64 { return p.a; } let p = P { a: 1 }; f(p);",
        );
        assert!(result.is_ok(), "{result:?}");

        let result = infer_last(
            "struct P { a: i64, } def f(x: i64): i64 { return x; } let p = P { a: 1 }; f(p);",
        );
        assert!(
            matches!(
                result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::TypeMismatch { .. },
                    ..
                })
            ),
            "{result:?}"
        );
    }

    #[test]
    fn resolves_struct_type_names() {
        for code in [
            "struct P { a: i64, } def f(p: P): i64 { return 1; } f;",
            "struct P { a: i64, } def f(p: P): P { return p; } f;",
            "struct P { a: i64, } struct Q { p: P, } let q: Q = Q { p: P { a: 1 } }; q;",
        ] {
            let result = infer_last(code);
            assert!(result.is_ok(), "expected Ok for {code}, got {result:?}");
        }
    }

    #[test]
    fn resolved_struct_type_is_the_definition() {
        let inferred = infer_last("struct P { a: i64, } P { a: 1 };").unwrap();
        assert!(matches!(inferred, Type::Struct(def) if def.name == "P"));
    }

    #[test]
    fn type_error_for_unknown_type() {
        for code in [
            "def f(p: P): i64 { return 1; } f;",
            "def f(): P { return 0; } f;",
            "struct Q { p: P, } 1;",
            "let x = 1; let y: x = 1; y;",
            "0 as P;",
        ] {
            let result = infer_last(code);
            assert!(
                matches!(
                    &result,
                    Err(TypeCheckError {
                        kind: TypeCheckErrorKind::UnknownType(_),
                        ..
                    })
                ),
                "expected UnknownType for {code}, got {result:?}"
            );
        }
    }

    #[test]
    fn generic_struct_fields_take_type_argument() {
        let inferred = infer_last("struct N<T> { value: T, } N<i64> { value: 1 };").unwrap();
        let Type::Struct(def) = inferred else {
            panic!("expected a struct, got {inferred}");
        };
        assert_eq!(def.fields[0].ftype, Type::Int(IntType::I64));
    }

    #[test]
    fn generic_does_not_leak_out_of_struct() {
        for code in [
            "struct N<T> { value: T, } let x: T = 1; x;",
            "struct N<T> { value: T, } struct M { value: T, } 1;",
            "struct N<T> { value: T, } def f(t: T): i64 { return 1; } f;",
        ] {
            let result = infer_last(code);
            assert!(
                matches!(
                    &result,
                    Err(TypeCheckError {
                        kind: TypeCheckErrorKind::UnknownType(name),
                        ..
                    }) if name == "T"
                ),
                "expected UnknownType(T) for {code}, got {result:?}"
            );
        }
    }

    #[test]
    fn type_error_for_unknown_type_in_generic_struct() {
        let result = infer_last("struct N<T> { value: U, } 1;");
        assert!(
            matches!(
                &result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::UnknownType(name),
                    ..
                }) if name == "U"
            ),
            "{result:?}"
        );
    }

    const NODE: &str = "struct N<T> { value: T, } ";

    fn infer_with_node(code: &str) -> Result<Type, TypeCheckError> {
        infer_last(&format!("{NODE}{code}"))
    }

    fn is_mismatch(result: &Result<Type, TypeCheckError>) -> bool {
        matches!(
            result,
            Err(TypeCheckError {
                kind: TypeCheckErrorKind::TypeMismatch { .. },
                ..
            })
        )
    }

    #[test]
    fn generic_field_takes_type_argument() {
        assert_eq!(
            infer_with_node("let n = N<i64> { value: 1 }; n.value;").unwrap(),
            Type::Int(IntType::I64)
        );
        assert_eq!(
            infer_with_node("let n = N<u8> { value: 1 }; n.value;").unwrap(),
            Type::Int(IntType::U8)
        );
        assert_eq!(
            infer_with_node("let n = N<char> { value: 'a' }; n.value;").unwrap(),
            Type::Char
        );
    }

    #[test]
    fn generic_field_takes_struct_type_argument() {
        let result = infer_with_node(
            "struct Tok { kind: u8, } let n = N<Tok> { value: Tok { kind: 1 } }; n.value.kind;",
        );
        assert_eq!(result.unwrap(), Type::Int(IntType::U8));
    }

    #[test]
    fn generic_struct_as_function_arg() {
        let result = infer_with_node(
            "struct Tok { kind: u8, } def push(n: N<Tok>, v: Tok) { n.value = v; } push;",
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn nested_type_arguments() {
        assert_eq!(
            infer_with_node("let n = N<N<u8>> { value: N<u8> { value: 1 } }; n.value.value;")
                .unwrap(),
            Type::Int(IntType::U8)
        );
    }

    #[test]
    fn type_mismatch_assigning_to_generic_field() {
        let result = infer_with_node(
            "struct Tok { kind: u8, } let n = N<i64> { value: 1 }; let t = Tok { kind: 1 }; n.value = t; 1;",
        );
        assert!(is_mismatch(&result), "{result:?}");
    }

    #[test]
    fn different_instantiations_are_different_types() {
        let result =
            infer_with_node("let a = N<i64> { value: 1 }; let b = N<u8> { value: 1 }; a = b; 1;");
        assert!(is_mismatch(&result), "{result:?}");
    }

    #[test]
    fn same_instantiations_are_the_same_type() {
        let result =
            infer_with_node("let a = N<i64> { value: 1 }; let b = N<i64> { value: 2 }; a = b; 1;");
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn type_error_for_unknown_type_argument() {
        let result = infer_with_node("let n: N<Q> = 1; n;");
        assert!(
            matches!(
                &result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::UnknownType(name),
                    ..
                }) if name == "Q"
            ),
            "{result:?}"
        );
    }

    #[test]
    fn type_error_for_wrong_number_of_type_arguments() {
        for code in [
            "let n: N<i64, u8> = 1; n;",
            "struct P { a: i64, } let p: P<i64> = 1; p;",
        ] {
            let result = infer_with_node(code);
            assert!(
                matches!(
                    result,
                    Err(TypeCheckError {
                        kind: TypeCheckErrorKind::IncorrectNumberOfGenerics { .. },
                        ..
                    })
                ),
                "expected IncorrectNumberOfGenerics for {code}, got {result:?}"
            );
        }
    }

    #[test]
    fn infers_type_from_function_call() {
        assert_eq!(
            infer_last("def add (a: u32, b: u32): u32 {a + b} add(1, 2);").unwrap(),
            Type::Int(IntType::U32)
        );
    }

    #[test]
    fn infers_type_from_function_call_plus_variable() {
        assert_eq!(
            infer_last("def add (a: u32, b: u32): u32 {a + b} let c: u32 = 3; add(1, 2) + c;")
                .unwrap(),
            Type::Int(IntType::U32)
        );
    }

    #[test]
    fn infers_type_from_unary_op() {
        assert_eq!(
            infer_last("let a: i32 = 1; -a;").unwrap(),
            Type::Int(IntType::I32)
        );
    }

    #[test]
    fn infers_type_from_postfix_op() {
        assert_eq!(
            infer_last("let a: i32 = 1; a++;").unwrap(),
            Type::Int(IntType::I32)
        );
    }

    #[test]
    fn infers_type_from_boolean_literal() {
        assert_eq!(infer_last("true;").unwrap(), Type::Boolean);
        assert_eq!(infer_last("false;").unwrap(), Type::Boolean);
    }

    #[test]
    fn infers_type_from_boolean_variable() {
        assert_eq!(infer_last("let a = true; a;").unwrap(), Type::Boolean);
    }

    #[test]
    fn infers_type_from_boolean_binary_op() {
        assert_eq!(infer_last("true && false;").unwrap(), Type::Boolean);
    }

    // Might want to enable this again once I implement `true as u32`
    // #[test]
    // fn type_error_for_boolean_plus_number() {
    //     let result = infer_last("let a: i32 = 1; true + a;");
    //     assert!(
    //         matches!(
    //             result,
    //             Err(TypeCheckError {
    //                 kind: TypeCheckErrorKind::TypeMismatch { .. },
    //                 ..
    //             })
    //         ),
    //         "expected TypeMismatch, got {result:?}"
    //     );
    // }

    #[test]
    fn infers_boolean_from_comparison() {
        for op in ["<", "<=", ">", ">=", "==", "!="] {
            assert_eq!(
                infer_last(&format!("let a: i32 = 1; let b: i32 = 2; a {op} b;")).unwrap(),
                Type::Boolean,
                "{op}"
            );
        }
    }

    #[test]
    fn infers_boolean_from_not() {
        assert_eq!(infer_last("let a: i32 = 1; !a;").unwrap(), Type::Boolean);
    }

    #[test]
    fn type_error_for_comparing_mismatched_types() {
        let result = infer_last("let a: u32 = 1; let b: i32 = 2; a < b;");
        assert!(
            matches!(
                result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::TypeMismatch { .. },
                    ..
                })
            ),
            "expected TypeMismatch, got {result:?}"
        );
    }

    fn defined_functions(code: &str) -> Vec<String> {
        let mut program = parse(lex(code, 0).unwrap()).unwrap();
        check_types(&mut program).unwrap();
        program
            .block
            .children
            .iter()
            .filter_map(|child| match child {
                StatementOrExpression::Statement(statement) => match statement.as_ref() {
                    Statement::FunctionDefinition(def) => Some(def.signature.name.clone()),
                    _ => None,
                },
                StatementOrExpression::Expression(_) => None,
            })
            .collect()
    }

    #[test]
    fn generic_function_returns_argument_type() {
        assert_eq!(
            infer_last("def id<T>(x: T): T { return x; } let a: u8 = 1; id(a);").unwrap(),
            Type::Int(IntType::U8)
        );
    }

    #[test]
    fn generic_function_infers_type_argument_from_struct() {
        assert_eq!(
            infer_with_node(
                "def first<T>(n: N<T>): T { return n.value; } let n = N<u32> { value: 1 }; first(n);"
            )
            .unwrap(),
            Type::Int(IntType::U32)
        );
    }

    #[test]
    fn generic_function_prefers_concrete_type_over_literal() {
        assert_eq!(
            infer_last("def pick<T>(a: T, b: T): T { return a; } let b: u8 = 2; pick(1, b);")
                .unwrap(),
            Type::Int(IntType::U8)
        );
    }

    #[test]
    fn generic_function_defaults_literal_to_i64() {
        assert_eq!(
            infer_last("def id<T>(x: T): T { return x; } id(5);").unwrap(),
            Type::Int(IntType::I64)
        );
    }

    #[test]
    fn generic_function_resolves_type_parameter_in_body() {
        assert_eq!(
            infer_with_node(
                "def make<T>(v: T): N<T> { let n: N<T> = N<T> { value: v }; return n; } let b: u8 = 1; let m = make(b); m.value;"
            )
            .unwrap(),
            Type::Int(IntType::U8)
        );
    }

    #[test]
    fn type_mismatch_between_generic_arguments() {
        let result = infer_last(
            "def pair<T>(a: T, b: T) { } let a: u8 = 1; let b: bool = true; pair(a, b);",
        );
        assert!(is_mismatch(&result), "{result:?}");
    }

    #[test]
    fn type_error_in_generic_body_reported_on_instantiation() {
        let result = infer_last("def f<T>(x: T): bool { return x; } let a: u8 = 1; f(a);");
        assert!(is_mismatch(&result), "{result:?}");
    }

    #[test]
    fn generic_function_body_is_not_checked_without_a_call() {
        assert!(infer_last("def f<T>(x: T): bool { return x; } 1;").is_ok());
    }

    #[test]
    fn generic_function_creates_one_instance_per_type() {
        assert_eq!(
            defined_functions(
                "def id<T>(x: T): T { return x; } let a: u8 = 1; let b: u32 = 2; id(a); id(b); id(a);"
            ),
            vec!["id", "id__u32", "id__u8"]
        );
    }

    #[test]
    fn generic_function_instance_name_is_a_valid_label() {
        assert_eq!(
            defined_functions(&format!(
                "{NODE}def first<T>(n: N<T>): T {{ return n.value; }} let n = N<N<u8>> {{ value: N<u8> {{ value: 1 }} }}; first(n);"
            )),
            vec!["first", "first__N_u8_"]
        );
    }

    #[test]
    fn recursive_generic_function() {
        assert_eq!(
            infer_last(
                "def count<T>(x: T, n: i64): i64 { if n == 0 { return 0; } return 1 + count(x, n - 1); } let a: u8 = 1; count(a, 3);"
            )
            .unwrap(),
            Type::Int(IntType::I64)
        );
    }

    #[test]
    fn generic_function_called_in_nested_block_then_outside() {
        assert_eq!(
            infer_last("def id<T>(x: T): T { return x; } let a: u8 = 1; if true { id(a); } id(a);")
                .unwrap(),
            Type::Int(IntType::U8)
        );
    }

    #[test]
    fn generic_inferred_from_declared_return_type() {
        assert_eq!(
            defined_functions(&format!(
                "{NODE}def make<T>(): N<T> {{ let n: N<T> = make(); return n; }} let n: N<u8> = make();"
            )),
            vec!["make", "make__u8"]
        );
    }

    #[test]
    fn type_error_for_uninferable_generic() {
        let result = infer_last("def f<T>(x: u8): u8 { return x; } f(1);");
        assert!(
            matches!(
                result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::CannotInferGeneric(ref name),
                    ..
                }) if name == "T"
            ),
            "{result:?}"
        );
    }

    #[test]
    fn generic_function_body_cannot_see_caller_locals() {
        let result =
            infer_last("def f<T>(x: T): T { return y; } if true { let y: u8 = 1; f(y); } 1;");
        assert!(
            matches!(
                result,
                Err(TypeCheckError {
                    kind: TypeCheckErrorKind::IdentifierNotFound(ref name),
                    ..
                }) if name == "y"
            ),
            "{result:?}"
        );
    }

    #[test]
    fn generic_function_shadowed_in_inner_block_does_not_leak() {
        assert_eq!(
            infer_last(
                "def g<T>(x: T): T { return x; } if true { def g<T>(x: T): bool { return true; } } let a: u8 = 1; g(a);"
            )
            .unwrap(),
            Type::Int(IntType::U8)
        );
    }
}
