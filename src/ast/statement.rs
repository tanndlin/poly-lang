use std::rc::Rc;

use crate::ast::{
    Assignment, BreakStatement, Child, ContinueStatement, Declaration, EnumDefinition,
    ExternDeclaration, ForLoop, FunctionDefinition, ReturnStatement, StructDefinition, WhileLoop,
};
use derive_more::{Display, From};

#[derive(Debug, Clone, From, Display)]
pub enum Statement {
    Assignment(Assignment),
    Declaration(Declaration),
    ForLoop(ForLoop),
    FunctionDefinition(Rc<FunctionDefinition>),
    ExternDeclaration(Rc<ExternDeclaration>),
    StructDefinition(Rc<StructDefinition>),
    EnumDefinition(Rc<EnumDefinition>),
    Return(ReturnStatement),
    WhileLoop(WhileLoop),
    Break(BreakStatement),
    Continue(ContinueStatement),
}

impl Statement {
    // Block statements (while, def) are not terminated by a semicolon
    pub fn requires_semicolon(&self) -> bool {
        !matches!(
            self,
            Statement::ForLoop(_)
                | Statement::WhileLoop(_)
                | Statement::FunctionDefinition(_)
                | Statement::StructDefinition(_)
                | Statement::EnumDefinition(_)
        )
    }

    pub fn children(&self) -> impl Iterator<Item = Child<'_>> {
        let children = match self {
            Statement::Assignment(Assignment {
                lhs, expression, ..
            }) => vec![Child::Expression(lhs), Child::Expression(expression)],
            Statement::Declaration(Declaration { value, .. }) => vec![Child::Expression(value)],
            Statement::ForLoop(ForLoop { range, block, .. }) => vec![
                Child::Expression(&range.start),
                Child::Expression(&range.end),
                Child::Block(block),
            ],
            Statement::WhileLoop(WhileLoop { condition, block }) => {
                vec![Child::Expression(condition), Child::Block(block)]
            }
            Statement::Return(ReturnStatement { expr, .. }) => {
                expr.iter().map(Child::Expression).collect()
            }
            Statement::FunctionDefinition(def) => {
                vec![Child::Block(&def.body)]
            }
            Statement::StructDefinition(_)
            | Statement::ExternDeclaration(_)
            | Statement::EnumDefinition(_)
            | Statement::Break(_)
            | Statement::Continue(_) => vec![],
        };
        children.into_iter()
    }
}
