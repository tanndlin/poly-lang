use std::{borrow::Cow, collections::HashSet, rc::Rc};

use crate::{
    ast::{
        AssignOp, Assignment, Block, Declaration, EnumDefinition, ExpressionKind, ForLoop,
        FunctionDefinition, IfStatement, MatchStatement, ReturnStatement, Signature, Statement,
        StatementOrExpression, StructDefinition, WhileLoop,
    },
    error::At,
    type_check::{
        FunctionType, Type, TypeCheckError, TypeCheckErrorKind, TypeScope, check_binary,
        check_types_expression, check_types_expression_expecting, expect_type, unify,
    },
    types::Span,
};

impl Block {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<Type, TypeCheckError> {
        type_scope.push();
        let result = self.declare(type_scope).and_then(|()| {
            let mut block_type = Type::Unit;
            for child in &mut self.children {
                block_type = match child {
                    StatementOrExpression::Statement(statement) => {
                        match statement.as_mut() {
                            Statement::StructDefinition(_) | Statement::EnumDefinition(_) => {}
                            Statement::FunctionDefinition(s) => check_function_body(s, type_scope)?,
                            s => s.check_types(type_scope)?,
                        }
                        Type::Unit
                    }
                    StatementOrExpression::Expression(expression) => {
                        check_types_expression(expression, type_scope)?.clone()
                    }
                };
            }
            Ok(if self.has_value {
                block_type
            } else {
                Type::Unit
            })
        });
        type_scope.pop();
        result
    }

    fn declare(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        let mut structs = vec![];
        for child in &mut self.children {
            if let StatementOrExpression::Statement(statement) = child {
                match statement.as_mut() {
                    Statement::StructDefinition(s) => {
                        s.declare(type_scope)?;
                        structs.push(s);
                    }
                    Statement::EnumDefinition(s) => s.check_types(type_scope)?,
                    _ => {}
                }
            }
        }

        for i in value_dependency_order(&structs) {
            check_struct(structs[i], type_scope)?;
        }

        for child in &mut self.children {
            if let StatementOrExpression::Statement(statement) = child
                && let Statement::FunctionDefinition(s) = statement.as_mut()
            {
                declare_function(s, type_scope)?;
            }
        }
        Ok(())
    }

    pub fn always_returns(&self) -> bool {
        self.children.iter().any(|child| match child {
            StatementOrExpression::Statement(statement) => {
                matches!(**statement, Statement::Return(_))
            }
            StatementOrExpression::Expression(e) => match &e.kind {
                ExpressionKind::If(i) => {
                    i.block.always_returns()
                        && i.else_block.as_ref().is_some_and(Block::always_returns)
                }
                ExpressionKind::Match(m) => m.cases.iter().all(|c| c.block.always_returns()),
                _ => false,
            },
        })
    }
}

fn check_struct(
    def: &mut Rc<StructDefinition>,
    type_scope: &mut TypeScope,
) -> Result<(), TypeCheckError> {
    Rc::make_mut(def).check_types(type_scope)?;
    type_scope.insert(def.name.clone(), Type::Struct(Rc::clone(def)));
    Ok(())
}

fn value_dependency_order(structs: &[&mut Rc<StructDefinition>]) -> Vec<usize> {
    let mut visited = vec![false; structs.len()];
    let mut order = vec![];
    for i in 0..structs.len() {
        visit_value_dependencies(i, structs, &mut visited, &mut order);
    }
    order
}

fn visit_value_dependencies(
    i: usize,
    structs: &[&mut Rc<StructDefinition>],
    visited: &mut [bool],
    order: &mut Vec<usize>,
) {
    if visited[i] {
        return;
    }
    visited[i] = true;

    let mut names = vec![];
    for field in &structs[i].fields {
        value_dependencies(&field.ftype, &mut names);
    }
    for name in names {
        if let Some(dep) = structs.iter().position(|s| s.name == name) {
            visit_value_dependencies(dep, structs, visited, order);
        }
    }
    order.push(i);
}

fn value_dependencies<'a>(t: &'a Type, names: &mut Vec<&'a str>) {
    if let Type::Named {
        name,
        concrete_generics,
        ..
    } = t
    {
        names.push(name);
        for generic in concrete_generics {
            value_dependencies(generic, names);
        }
    }
}

impl StatementOrExpression {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        match self {
            StatementOrExpression::Statement(statement) => statement.check_types(type_scope),
            StatementOrExpression::Expression(expression) => {
                check_types_expression(expression, type_scope).map(|_| ())
            }
        }
    }
}

impl Statement {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        match self {
            Self::Assignment(s) => s.check_types(type_scope),
            Self::Declaration(s) => s.check_types(type_scope),
            Self::ForLoop(s) => s.check_types(type_scope),
            Self::FunctionDefinition(s) => {
                declare_function(s, type_scope)?;
                check_function_body(s, type_scope)
            }
            Self::StructDefinition(s) => {
                s.declare(type_scope)?;
                check_struct(s, type_scope)
            }
            Self::Return(s) => s.check_types(type_scope),
            Self::WhileLoop(s) => s.check_types(type_scope),
            Self::EnumDefinition(s) => s.check_types(type_scope),
            Self::Break(_) | Self::Continue(_) => Ok(()),
        }
    }
}

impl Assignment {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        let expected = check_types_expression(&mut self.lhs, type_scope)?.clone();
        let got = match self.op {
            AssignOp::Assign => check_types_expression(&mut self.expression, type_scope)?.clone(),
            AssignOp::Compound(op) => {
                check_binary(op, &mut self.lhs, &mut self.expression, type_scope)?
            }
        };

        expect_type(&self.expression, &expected, &got)
    }
}

impl Declaration {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        let expected = self
            .annotation
            .as_ref()
            .map(|t| type_scope.resolve(t).map(Cow::into_owned))
            .transpose()?;
        let got = check_types_expression_expecting(&mut self.value, expected.as_ref(), type_scope)?
            .clone();
        let declared = match expected {
            Some(expected) => {
                expect_type(&self.value, &expected, &got)?;
                expected
            }
            None => got,
        };

        type_scope.insert(self.ident.clone(), declared.clone());
        self.ident_type = Some(declared);
        Ok(())
    }
}

impl ForLoop {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        for bound in [&mut self.range.start, &mut self.range.end] {
            let got = check_types_expression(bound, type_scope)?.clone();
            expect_type(bound, &Type::Number, &got)?;
        }

        type_scope.push();
        type_scope.insert(self.ident.clone(), Type::Number);
        self.ident_type = Some(Type::Number);
        let result = self.block.check_types(type_scope).map(|_| ());
        type_scope.pop();
        result
    }
}

fn unify_branches(first: &Type, second: &Type, span: Span) -> Result<Type, TypeCheckError> {
    unify(first, second)
        .or_else(|| unify(second, first))
        .cloned()
        .ok_or_else(|| {
            TypeCheckErrorKind::BranchTypeMismatch {
                expected: Box::new(first.clone()),
                got: Box::new(second.clone()),
            }
            .at(span)
        })
}

fn declare_function(
    def: &mut Rc<FunctionDefinition>,
    type_scope: &mut TypeScope,
) -> Result<(), TypeCheckError> {
    if !def.signature.generics.is_empty() {
        type_scope.declare_generic_function(Rc::clone(def));
        return Ok(());
    }

    Rc::make_mut(def).signature.declare(type_scope)
}

fn check_function_body(
    def: &mut Rc<FunctionDefinition>,
    type_scope: &mut TypeScope,
) -> Result<(), TypeCheckError> {
    if !def.signature.generics.is_empty() {
        return Ok(());
    }

    Rc::make_mut(def).check_body(type_scope)
}

impl Signature {
    pub fn function_type(&self) -> FunctionType {
        FunctionType {
            args: self.args.iter().map(|a| a.atype.clone()).collect(),
            return_type: self.return_type.clone(),
        }
    }

    fn declare(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        for arg in &mut self.args {
            type_scope.resolve_in_place(&mut arg.atype)?;
        }
        type_scope.resolve_in_place(&mut self.return_type)?;
        type_scope.insert(
            self.name.clone(),
            Type::Function(Box::new(self.function_type())),
        );
        Ok(())
    }
}

impl FunctionDefinition {
    pub fn check_body(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        type_scope.push();
        type_scope.push_function(self.signature.return_type.clone());
        for arg in &self.signature.args {
            type_scope.insert(arg.name.clone(), arg.atype.clone());
        }
        let result = self.body.check_types(type_scope);
        type_scope.pop_function();
        type_scope.pop();
        result?;

        let signature = &self.signature;
        if signature.return_type != Type::Unit && !self.body.always_returns() {
            return Err(
                TypeCheckErrorKind::mismatch(signature.return_type.clone(), Type::Unit)
                    .at(signature.span),
            );
        }
        Ok(())
    }
}

impl EnumDefinition {
    pub fn check_types(self: &Rc<Self>, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        if type_scope.lookup(&self.name).is_some() {
            return Err(TypeCheckErrorKind::DuplicateIdentifiers(self.name.clone()).at(self.span));
        }

        for (i, variant) in self.variants.iter().enumerate() {
            if self.variants[..i].contains(variant) {
                return Err(TypeCheckErrorKind::DuplicateIdentifiers(variant.clone()).at(self.span));
            }
        }

        type_scope.insert(self.name.clone(), Type::Enum(Rc::clone(self)));
        Ok(())
    }
}

impl StructDefinition {
    pub fn declare(&self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        if type_scope.lookup(&self.name).is_some() {
            return Err(TypeCheckErrorKind::DuplicateIdentifiers(self.name.clone()).at(self.span));
        }

        type_scope.insert(
            self.name.clone(),
            Type::Named {
                name: self.name.clone(),
                concrete_generics: vec![],
                span: self.span,
            },
        );
        Ok(())
    }

    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        type_scope.push();
        for generic_name in &self.generics {
            type_scope.insert(generic_name.clone(), Type::Generic(generic_name.clone()));
        }

        let mut parent_structs = HashSet::from([self.name.clone()]);
        for field in &mut self.fields {
            type_scope.resolve_in_place(&mut field.ftype)?;
            type_scope.check_for_recursion(&field.ftype, field.span, &mut parent_structs)?;
        }
        type_scope.pop();
        Ok(())
    }
}

impl IfStatement {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<Type, TypeCheckError> {
        check_types_expression(&mut self.condition, type_scope)?;
        let block_ret = self.block.check_types(type_scope)?;
        let Some(else_block) = &mut self.else_block else {
            return Ok(Type::Unit);
        };
        let else_ret = else_block.check_types(type_scope)?;
        unify_branches(&block_ret, &else_ret, self.condition.span)
    }
}

impl MatchStatement {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<Type, TypeCheckError> {
        let expected = check_types_expression(&mut self.lhs, type_scope)?.clone();
        let mut match_type = None;
        for case in &mut self.cases {
            let got = check_types_expression(&mut case.rhs, type_scope)?.clone();
            expect_type(&case.rhs, &expected, &got)?;
            let case_type = case.block.check_types(type_scope)?;
            match_type = Some(match match_type {
                Some(match_type) => unify_branches(&match_type, &case_type, case.rhs.span)?,
                None => case_type,
            });
        }
        if let Some(default) = &mut self.default {
            let default_type = default.check_types(type_scope)?;
            return match match_type {
                Some(match_type) => unify_branches(&match_type, &default_type, self.span),
                None => Ok(default_type),
            };
        }
        self.check_exhaustive(&expected)?;
        Ok(match expected {
            Type::Enum(_) => match_type.unwrap_or(Type::Unit),
            _ => Type::Unit,
        })
    }

    fn check_exhaustive(&self, matched: &Type) -> Result<(), TypeCheckError> {
        let Type::Enum(enum_def) = matched else {
            return Ok(());
        };

        let covered: HashSet<&str> = self
            .cases
            .iter()
            .filter_map(|case| match &case.rhs.kind {
                ExpressionKind::EnumVariant { variant_name, .. } => Some(variant_name.as_str()),
                _ => None,
            })
            .collect();

        let missing: Vec<String> = enum_def
            .variants
            .iter()
            .filter(|variant| !covered.contains(variant.as_str()))
            .cloned()
            .collect();

        if missing.is_empty() {
            Ok(())
        } else {
            Err(TypeCheckErrorKind::NonExhaustiveMatch {
                enum_type: enum_def.clone(),
                missing,
            }
            .at(self.span))
        }
    }
}

impl ReturnStatement {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        let got = match &mut self.expr {
            Some(expr) => check_types_expression(expr, type_scope)?.clone(),
            None => Type::Unit,
        };
        let Some(expected) = type_scope.expected_return_type().cloned() else {
            return Ok(());
        };
        match &self.expr {
            Some(expr) => expect_type(expr, &expected, &got),
            None if expected == Type::Unit => Ok(()),
            None => Err(TypeCheckErrorKind::mismatch(expected, got).at(self.span)),
        }
    }
}

impl WhileLoop {
    pub fn check_types(&mut self, type_scope: &mut TypeScope) -> Result<(), TypeCheckError> {
        check_types_expression(&mut self.condition, type_scope)?;
        self.block.check_types(type_scope).map(|_| ())
    }
}
