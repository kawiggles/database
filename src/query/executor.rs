use std::vec::IntoIter;

use crate::{
    errors::{DbResult},
    query::binder::{BoundExpr, BoundStatement},
    store::{
        Store,
        relation::{Row, schema::Type},
    },
};

pub enum QueryResult {
    Rows {
        names: Vec<String>,
        types: Vec<Type>,
        rows: Vec<Row>,
    },
    Command {
        tag: &'static str,
        count: Option<usize>
    },
}

trait Executor {
    pub fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>>;
}

pub fn execute(statement: BoundStatement, store: &mut Store) -> DbResult<QueryResult> {
    match statement {
        BoundStatement::Create(c) => {
            let schema = ;
            let tid = store.catalog.create_table(&c.name, schema, &mut store.pager)?;
        },
        BoundStatement::Drop(d) => todo!(),
        BoundStatement::Select(s) => todo!(),
        BoundStatement::Insert(i) => todo!(),
        BoundStatement::Update(u) => todo!(),
        BoundStatement::Delete(d) => todo!(),
    }
}

pub struct SeqScan{
    table: usize,
    rows: Option<IntoIter<Row>>
}

impl SeqScan {
    pub fn new(table: usize) -> DbResult<Self> {
        Ok(Self { table, rows: None })
    }
}

impl Executor for SeqScan {
    fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>> {
        if let Some(rows) = &mut self.rows {
            Ok(rows.next())
        } else {
            let mut rows = store.catalog
                .lookup_by_tid(self.table)?
                .scan(&mut store.pager)?
                .into_iter();
            let next = rows.next();
            self.rows = Some(rows);

            Ok(next)
        }
    }
}

pub struct Filter {
    input: Box<dyn Executor>,
    pred: BoundExpr,
}

impl Filter {
    pub fn new(input: Box<dyn Executor>, predicate: BoundExpr) -> Self {
        Self { input, pred: predicate }
    }
}

impl Executor for Filter {
    pub fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>> {
        while let Some(row) = self.input.next(store) {
            self.pred.eval(row)
        }
    }
}

pub struct Project {
    input: Box<dyn Executor>,
    exprs: Vec<BoundExpr>,
    names: Vec<String>,
}

impl Project {
    pub fn new(operator: Box<dyn Executor>, columns: Vec<String>, exprs: Vec<BoundExpr>) -> Self {
        Self { input: operator, exprs, names: columns }
    }
}

pub struct Values {
}

pub struct Insert {
}

pub struct Update {
}

pub struct Delete {
}
