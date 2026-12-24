use std::collections::HashMap;

use crate::evaluation::Value;

/// The values of the variables that are in scope, innermost scope last
pub struct Scope {
    scopes: Vec<HashMap<String, Value>>,
}

impl Default for Scope {
    fn default() -> Self {
        // The global scope, which `insert` relies on being there
        Self {
            scopes: vec![HashMap::new()],
        }
    }
}

impl Scope {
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
}
