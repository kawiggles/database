pub mod lexer;
pub mod ast;
pub mod binder;
pub mod executor;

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

impl Query {
    pub fn execute(&self, db: &std::sync::RwLock<Store>) -> DbResult<QueryResult> {
        let mut store = db.write().unwrap();
        let tokens = lexerize(self.0.as_bytes())?;
        let ast = make_ast(tokens).or_else(|e| Err(UserErr::BadQuery(e)))?;
        let bound = BoundStatement::bind_statement(ast, &store.catalog)?;
        exec(bound, &mut store)
    }
}
