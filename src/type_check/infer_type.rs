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
        ast::StatementOrExpression,
        lex::lex,
        parse::parse,
        type_check::{Type, TypeCheckError, TypeCheckErrorKind, TypeScope, check_types_expression},
    };

    fn infer_last(code: &str) -> Result<Type, TypeCheckError> {
        let mut program = parse(lex(code, 0).unwrap()).unwrap();
        let mut type_scope = TypeScope::default();
        let (last, rest) = program.block.children.split_last_mut().unwrap();
        for child in rest {
            match child {
                StatementOrExpression::Statement(s) => s.check_types(&mut type_scope)?,
                StatementOrExpression::Expression(e) => {
                    check_types_expression(e, &mut type_scope)?;
                }
            }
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
}
