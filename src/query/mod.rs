pub mod lexer;
pub mod ast;
pub mod binder;
pub mod executor;

use std::fmt::Display;

use crate::{
    errors::{DbResult, UserErr},
    query::{
        lexer::lexerize,
        ast::make_ast,
        binder::BoundStatement,
        executor::execute as exec,
    },
    store::{
        Store,
        relation::{Row, schema::Type}
    },
};


#[derive(Debug)]
pub struct Query(pub String);

pub enum QueryResult {
    Rows {
        names: Vec<String>,
        types: Vec<Type>,
        rows: Vec<Row>,
    },
    Command {
        tag: &'static str,
        count: Option<usize>,
    },
}

impl Display for QueryResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            QueryResult::Command { tag, count } => {
                write!(f, "Completed command: {} with count {}", tag, count.unwrap_or(0))
            },
            QueryResult::Rows { names, types, rows } => {
                let mut header = String::from("Columns: ");
                for (name, ty) in names.iter().zip(types.iter()) {
                    header.push_str(&format!("{} ({}) | ", name, ty));
                }

                write!(f, "{}\n", header)?;

                for (i, row) in rows.into_iter().enumerate() {
                    let mut text = String::from(format!("Row {}: ", i));
                    for val in row.0.iter() {
                        if let Some(item) = val {
                            text.push_str(&format!("{} | ", item.print()));
                        }
                    }

                    write!(f, "{}\n", text)?;
                }
                Ok(())
            }
        }
    }
}

impl Query {
    pub fn execute(&self, db: &std::sync::RwLock<Store>) -> DbResult<QueryResult> {
        let mut store = db.write().unwrap();
        let tokens = lexerize(self.0.as_bytes())?;
        let ast = make_ast(tokens).or_else(|e| Err(UserErr::BadQuery(e)))?;
        let bound = BoundStatement::bind_statement(ast, &store.catalog)?;
        exec(bound, &mut store)
    }
}
