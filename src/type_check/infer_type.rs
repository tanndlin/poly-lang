use crate::type_check::Type;

pub fn unify<'a>(a: &'a Type, b: &'a Type) -> Option<&'a Type> {
    match (a, b) {
        _ if a == b => Some(a),
        (Type::Number, Type::Boolean) => Some(a),
        (Type::Function(f), _) if f.return_type == *b => Some(b),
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
        assert_eq!(infer_last("1;").unwrap(), Type::Number);
    }

    #[test]
    fn infers_type_from_variable() {
        assert_eq!(infer_last("let a: number = 1; a;").unwrap(), Type::Number);
    }

    #[test]
    fn infers_type_from_binary_op_literals() {
        assert_eq!(infer_last("1 + 2;").unwrap(), Type::Number);
    }

    #[test]
    fn infers_type_from_untyped_variable() {
        assert_eq!(infer_last("let a = 1; a;").unwrap(), Type::Number);
    }

    #[test]
    fn infers_type_from_typed_variable_plus_literal() {
        assert_eq!(
            infer_last("let a: number = 1; a + 2;").unwrap(),
            Type::Number
        );
    }

    #[test]
    fn infers_type_from_literal_plus_typed_variable() {
        assert_eq!(
            infer_last("let a: number = 1; 2 + a;").unwrap(),
            Type::Number
        );
    }

    #[test]
    fn infers_type_from_same_typed_variables() {
        assert_eq!(
            infer_last("let a: number = 1; let b: number = 2; a + b;").unwrap(),
            Type::Number
        );
    }

    #[test]
    fn infers_type_from_nested_binary_ops() {
        assert_eq!(
            infer_last("let a: number = 1; let b: number = 2; a + b * 3;").unwrap(),
            Type::Number
        );
    }

    #[test]
    fn type_error_for_mismatched_variables() {
        let result = infer_last("enum C { X, } let a = 1; let b = C::X; a + b;");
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
        let result = infer_last("enum C { X, } let a = 1; let b = C::X; (a + 1) * (b + 2);");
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
            "struct P { a: number, } let p = P { a: 1 }; p % p;",
            "struct P { a: number, } let p = P { a: 1 }; p + 1;",
            "struct P { a: number, } let p = P { a: 1 }; p == p;",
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
    fn struct_as_defined_function_arg() {
        let result = infer_last(
            "struct P { a: number, } def f(p: P): number { return p.a; } let p = P { a: 1 }; f(p);",
        );
        assert!(result.is_ok(), "{result:?}");

        let result = infer_last(
            "struct P { a: number, } def f(x: number): number { return x; } let p = P { a: 1 }; f(p);",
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
            "struct P { a: number, } def f(p: P): number { return 1; } f;",
            "struct P { a: number, } def f(p: P): P { return p; } f;",
            "struct P { a: number, } struct Q { p: P, } let q: Q = Q { p: P { a: 1 } }; q;",
        ] {
            let result = infer_last(code);
            assert!(result.is_ok(), "expected Ok for {code}, got {result:?}");
        }
    }

    #[test]
    fn resolved_struct_type_is_the_definition() {
        let inferred = infer_last("struct P { a: number, } P { a: 1 };").unwrap();
        assert!(matches!(inferred, Type::Struct(def) if def.name == "P"));
    }

    #[test]
    fn type_error_for_unknown_type() {
        for code in [
            "def f(p: P): number { return 1; } f;",
            "def f(): P { return 0; } f;",
            "struct Q { p: P, } 1;",
            "let x = 1; let y: x = 1; y;",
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
        let inferred = infer_last("struct N<T> { value: T, } N<number> { value: 1 };").unwrap();
        let Type::Struct(def) = inferred else {
            panic!("expected a struct, got {inferred}");
        };
        assert_eq!(def.fields[0].ftype, Type::Number);
    }

    #[test]
    fn generic_does_not_leak_out_of_struct() {
        for code in [
            "struct N<T> { value: T, } let x: T = 1; x;",
            "struct N<T> { value: T, } struct M { value: T, } 1;",
            "struct N<T> { value: T, } def f(t: T): number { return 1; } f;",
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
            infer_with_node("let n = N<number> { value: 1 }; n.value;").unwrap(),
            Type::Number
        );
        assert_eq!(
            infer_with_node("let n = N<bool> { value: true }; n.value;").unwrap(),
            Type::Boolean
        );
    }

    #[test]
    fn generic_field_takes_struct_type_argument() {
        let result = infer_with_node(
            "struct Tok { kind: number, } let n = N<Tok> { value: Tok { kind: 1 } }; n.value.kind;",
        );
        assert_eq!(result.unwrap(), Type::Number);
    }

    #[test]
    fn generic_struct_as_function_arg() {
        let result = infer_with_node(
            "struct Tok { kind: number, } def push(n: N<Tok>, v: Tok) { n.value = v; } push;",
        );
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn nested_type_arguments() {
        assert_eq!(
            infer_with_node(
                "let n = N<N<number>> { value: N<number> { value: 1 } }; n.value.value;"
            )
            .unwrap(),
            Type::Number
        );
    }

    #[test]
    fn type_mismatch_assigning_to_generic_field() {
        let result = infer_with_node(
            "struct Tok { kind: number, } let n = N<number> { value: 1 }; let t = Tok { kind: 1 }; n.value = t; 1;",
        );
        assert!(is_mismatch(&result), "{result:?}");
    }

    #[test]
    fn different_instantiations_are_different_types() {
        let result = infer_with_node(
            "let a = N<number> { value: 1 }; let b = N<bool> { value: true }; a = b; 1;",
        );
        assert!(is_mismatch(&result), "{result:?}");
    }

    #[test]
    fn same_instantiations_are_the_same_type() {
        let result = infer_with_node(
            "let a = N<number> { value: 1 }; let b = N<number> { value: 2 }; a = b; 1;",
        );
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
            "let n: N<number, number> = 1; n;",
            "struct P { a: number, } let p: P<number> = 1; p;",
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
            infer_last("def add (a: number, b: number): number {a + b} add(1, 2);").unwrap(),
            Type::Number
        );
    }

    #[test]
    fn infers_type_from_function_call_plus_variable() {
        assert_eq!(
            infer_last(
                "def add (a: number, b: number): number {a + b} let c: number = 3; add(1, 2) + c;"
            )
            .unwrap(),
            Type::Number
        );
    }

    #[test]
    fn infers_type_from_unary_op() {
        assert_eq!(infer_last("let a: number = 1; -a;").unwrap(), Type::Number);
    }

    #[test]
    fn infers_type_from_postfix_op() {
        assert_eq!(infer_last("let a: number = 1; a++;").unwrap(), Type::Number);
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

    // Might want to enable this again
    // #[test]
    // fn type_error_for_boolean_plus_number() {
    //     let result = infer_last("let a: number = 1; true + a;");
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
                infer_last(&format!("let a: number = 1; let b: number = 2; a {op} b;")).unwrap(),
                Type::Boolean,
                "{op}"
            );
        }
    }

    #[test]
    fn infers_boolean_from_not() {
        assert_eq!(infer_last("let a: number = 1; !a;").unwrap(), Type::Boolean);
    }

    #[test]
    fn type_error_for_comparing_mismatched_types() {
        let result = infer_last("enum C { X, } let a = 1; let b = C::X; a < b;");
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
            infer_last("def id<T>(x: T): T { return x; } let a: number = 1; id(a);").unwrap(),
            Type::Number
        );
    }

    #[test]
    fn generic_function_infers_type_argument_from_struct() {
        assert_eq!(
            infer_with_node(
                "def first<T>(n: N<T>): T { return n.value; } let n = N<number> { value: 1 }; first(n);"
            )
            .unwrap(),
            Type::Number
        );
    }

    #[test]
    fn generic_function_resolves_type_parameter_in_body() {
        assert_eq!(
            infer_with_node(
                "def make<T>(v: T): N<T> { let n: N<T> = N<T> { value: v }; return n; } let b: number = 1; let m = make(b); m.value;"
            )
            .unwrap(),
            Type::Number
        );
    }

    #[test]
    fn type_mismatch_between_generic_arguments() {
        let result = infer_last(
            "def pair<T>(a: T, b: T) { } let a: number = 1; let b: bool = true; pair(a, b);",
        );
        assert!(is_mismatch(&result), "{result:?}");
    }

    #[test]
    fn type_error_in_generic_body_reported_on_instantiation() {
        let result = infer_last("def f<T>(x: T): bool { return x; } let a: number = 1; f(a);");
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
                "def id<T>(x: T): T { return x; } let a = 1; let b = true; id(a); id(b); id(a);"
            ),
            vec!["id", "id__bool", "id__number"]
        );
    }

    #[test]
    fn generic_function_instance_name_is_a_valid_label() {
        assert_eq!(
            defined_functions(&format!(
                "{NODE}def first<T>(n: N<T>): T {{ return n.value; }} let n = N<N<number>> {{ value: N<number> {{ value: 1 }} }}; first(n);"
            )),
            vec!["first", "first__N_number_"]
        );
    }

    #[test]
    fn recursive_generic_function() {
        assert_eq!(
            infer_last(
                "def count<T>(x: T, n: number): number { if n == 0 { return 0; } return 1 + count(x, n - 1); } let a: number = 1; count(a, 3);"
            )
            .unwrap(),
            Type::Number
        );
    }

    #[test]
    fn generic_function_called_in_nested_block_then_outside() {
        assert_eq!(
            infer_last(
                "def id<T>(x: T): T { return x; } let a: number = 1; if true { id(a); } id(a);"
            )
            .unwrap(),
            Type::Number
        );
    }

    #[test]
    fn generic_inferred_from_declared_return_type() {
        assert_eq!(
            defined_functions(&format!(
                "{NODE}def make<T>(): N<T> {{ let n: N<T> = make(); return n; }} let n: N<number> = make();"
            )),
            vec!["make", "make__number"]
        );
    }

    #[test]
    fn type_error_for_uninferable_generic() {
        let result = infer_last("def f<T>(x: number): number { return x; } f(1);");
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
            infer_last("def f<T>(x: T): T { return y; } if true { let y: number = 1; f(y); } 1;");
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
                "def g<T>(x: T): T { return x; } if true { def g<T>(x: T): bool { return true; } } let a: number = 1; g(a);"
            )
            .unwrap(),
            Type::Number
        );
    }
}
