use std::{collections::HashMap, mem};

use crate::evaluation::{EvaluationErrorKind, Object, Value, symbol_table::SymbolTable};

/// How many calls can be inside each other, so that endless recursion is an error instead of a
/// stack overflow
pub const MAX_CALL_DEPTH: usize = 256;

/// The state of the running program
pub struct Scope {
    /// The variables that are in scope, innermost last. Only holds the current function's
    scopes: Vec<HashMap<String, Value>>,
    pub symbols: SymbolTable,
    call_depth: usize,
    /// In the order that they were exported
    pub exported: Vec<Object>,
}

impl Scope {
    pub fn new(symbols: SymbolTable) -> Self {
        Self {
            // The global scope, which `insert` relies on being there
            scopes: vec![HashMap::new()],
            symbols,
            call_depth: 0,
            exported: vec![],
        }
    }

    pub fn insert(&mut self, name: String, value: Value) {
        self.scopes.last_mut().unwrap().insert(name, value);
    }

    pub fn lookup(&self, name: &str) -> Option<&Value> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    /// The variable's value in the scope that declared it, so that it can be reassigned
    pub fn lookup_mut(&mut self, name: &str) -> Option<&mut Value> {
        self.scopes.iter_mut().rev().find_map(|s| s.get_mut(name))
    }

    pub fn in_function(&self) -> bool {
        self.call_depth > 0
    }

    pub fn with_block<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(HashMap::new());
        let result = f(self);
        self.scopes.pop();
        result
    }

    /// Runs `f` with only the function's own variables in scope, not its caller's
    pub fn with_function<T>(
        &mut self,
        args: HashMap<String, Value>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> Result<T, EvaluationErrorKind> {
        if self.call_depth == MAX_CALL_DEPTH {
            return Err(EvaluationErrorKind::TooManyCalls);
        }

        let caller_scopes = mem::replace(&mut self.scopes, vec![args]);
        self.call_depth += 1;
        let result = f(self);
        self.call_depth -= 1;
        self.scopes = caller_scopes;
        Ok(result)
    }
}
