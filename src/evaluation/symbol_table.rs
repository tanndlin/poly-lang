use std::{collections::BTreeMap, rc::Rc};

use crate::ast::{Block, Child, FunctionDefinition, Statement, Walk};

/// Every function in the program, found before anything runs so that they can be called from
/// above their definition
#[derive(Default)]
pub struct SymbolTable {
    pub functions: BTreeMap<String, Rc<FunctionDefinition>>,
}

impl Block {
    pub fn discover(&self, symbols: &mut SymbolTable) {
        self.visit(&mut |child| {
            if let Child::Statement(Statement::FunctionDefinition(def)) = child {
                symbols
                    .functions
                    .insert(def.signature.name.clone(), Rc::clone(def));
            }
            true
        });
    }
}
