use std::{
    collections::{HashMap, HashSet},
    rc::Rc,
};

use crate::{
    builtins::BUILTINS,
    error::At,
    type_check::{Type, TypeCheckError, TypeCheckErrorKind},
    types::Span,
};

#[derive(Debug)]
pub struct TypeScope {
    scopes: Vec<HashMap<String, Type>>,
    return_types: Vec<Type>,
}

impl Default for TypeScope {
    fn default() -> Self {
        let builtins = BUILTINS
            .iter()
            .map(|builtin| {
                let function_type = Type::Function(Box::new(builtin.function_type()));
                (builtin.name.to_string(), function_type)
            })
            .collect();
        Self {
            scopes: vec![builtins],
            return_types: vec![],
        }
    }
}

impl TypeScope {
    pub fn push_function(&mut self, return_type: Type) {
        self.return_types.push(return_type);
    }

    pub fn pop_function(&mut self) {
        self.return_types.pop();
    }

    pub fn expected_return_type(&self) -> Option<&Type> {
        self.return_types.last()
    }

    pub fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    pub fn pop(&mut self) {
        self.scopes.pop();
    }

    pub fn insert(&mut self, name: String, t: Type) {
        self.scopes.last_mut().unwrap().insert(name, t);
    }

    pub fn lookup(&self, name: &str) -> Option<&Type> {
        self.scopes.iter().rev().find_map(|s| s.get(name))
    }

    /// Looks up the definition behind a type name. A struct that is still being declared stays
    /// `Named`.
    pub fn resolve(&self, t: &Type) -> Result<Type, TypeCheckError> {
        let Type::Named { name, span } = t else {
            return Ok(t.clone());
        };
        match self.lookup(name) {
            Some(Type::Named { .. }) => Ok(t.clone()),
            Some(definition @ (Type::Struct(_) | Type::Enum(_))) => Ok(definition.clone()),
            _ => Err(TypeCheckErrorKind::UnknownType(name.clone()).at(*span)),
        }
    }

    pub fn resolve_in_place(&self, t: &mut Type) -> Result<(), TypeCheckError> {
        *t = self.resolve(t)?;
        Ok(())
    }

    pub fn check_for_recursion(
        &self,
        t: &Type,
        span: Span,
        parent_structs: &mut HashSet<String>,
    ) -> Result<(), TypeCheckError> {
        let def = match t {
            Type::Struct(def) => Rc::clone(def),
            Type::Named { name, .. } if parent_structs.contains(name) => {
                return Err(TypeCheckErrorKind::RecursiveStruct(name.clone()).at(span));
            }
            Type::Named { .. } => match self.resolve(t) {
                Ok(Type::Struct(def)) => def,
                _ => return Ok(()),
            },
            _ => return Ok(()),
        };

        if !parent_structs.insert(def.name.clone()) {
            return Err(TypeCheckErrorKind::RecursiveStruct(def.name.clone()).at(span));
        }
        for field in &def.fields {
            self.check_for_recursion(&field.ftype, span, parent_structs)?;
        }
        parent_structs.remove(&def.name);
        Ok(())
    }
}
