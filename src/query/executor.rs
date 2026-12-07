use std::{
    vec::IntoIter,
    cmp::Ordering,
    iter,
};

use crate::{
    errors::{DbResult, UserErr},
    query::{
        ast::{BOp, UOp},
        binder::{BoundExpr, BoundStatement},
    },
    store::{
        Store,
        relation::{Row, schema::Type}, 
        value::Value,
    },
};

use super::QueryResult;

trait Executor {
    fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>>;
}

pub fn execute(statement: BoundStatement, store: &mut Store) -> DbResult<QueryResult> {
    let result = run(statement, store);
    match result {
        Ok(_) => store.pager.flush()?,
        Err(_) => store.rollback()?, // TODO: log the error that's returned
    }
    result
}

fn run(statement: BoundStatement, store: &mut Store) -> DbResult<QueryResult> {
    match statement {
        BoundStatement::Create(c) => {
            store.catalog.create_table(&c.name, c.columns, &mut store.pager)?;
            Ok(QueryResult::Command { tag: "CREATE TABLE", count: None })
        },
        BoundStatement::Drop(d) => {
            store.catalog.drop_table(d.0, &mut store.pager)?;
            Ok(QueryResult::Command { tag: "DROP TABLE", count: None })
        },
        BoundStatement::Select(s) => {
            let input = scan_with_filter(s.table, s.filter)?;
            let (names, exprs): (Vec<String>, Vec<BoundExpr>) = s.projections.into_iter()
                .map(|p| (p.name, p.expr))
                .unzip();
            let types = exprs.iter().map(|e| e.ty().unwrap_or(Type::Text)).collect();

            let mut project = Project::new(input, exprs);
            let rows = iter::from_fn(|| project.next(store).transpose())
                .collect::<DbResult<Vec<_>>>()?;

            Ok(QueryResult::Rows { names, types, rows })
        },
        BoundStatement::Insert(i) => {
            let values = Box::new(Values::new(i.values));
            let mut insert = Insert::new(values, i.table);
            let count = iter::from_fn(|| insert.next(store).transpose())
                .try_fold(0, |n, row| row.map(|_| n + 1))?;

            Ok(QueryResult::Command { tag: "INSERT 0", count: Some(count) }) // the 0 is for psql
        },
        BoundStatement::Update(u) => {
            let input = scan_with_filter(u.table, u.filter)?;
            let mut update = Update::new(input, u.table, u.assignments);
            let count = iter::from_fn(|| update.next(store).transpose())
                .try_fold(0, |n, row| row.map(|_| n + 1))?;

            Ok(QueryResult::Command { tag: "UPDATE", count: Some(count) })
        },
        BoundStatement::Delete(d) => {
            let input = scan_with_filter(d.table, d.filter)?;
            let mut delete = Delete::new(input, d.table);
            let count = iter::from_fn(|| delete.next(store).transpose())
                .try_fold(0, |n, row| row.map(|_| n + 1))?;

            Ok(QueryResult::Command { tag: "DELETE", count: Some(count) })
        }
    }
}

// TODO: the new functions are probably redundant, but may be of use in the future. If not, remove
// them and just use Self{} above

struct SeqScan{
    table: usize,
    rows: Option<IntoIter<Row>>
}

impl SeqScan {
    fn new(table: usize) -> DbResult<Self> {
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
    fn new(input: Box<dyn Executor>, predicate: BoundExpr) -> Self {
        Self { input, pred: predicate }
    }
}

impl Executor for Filter {
    /// filters a row before evaluation against a predicate, needs to come before Project
    fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>> {
        while let Some(row) = self.input.next(store)? {
            match eval(&self.pred, &row)? {
                Some(Value::Bool(true)) => return Ok(Some(row)),
                Some(Value::Bool(false)) | None => continue,
                Some(_) => unreachable!()
            }
        }
        Ok(None)
    }
}

fn scan_with_filter(tid: usize, filter: Option<BoundExpr>) -> DbResult<Box<dyn Executor>> {
    let scan = Box::new(SeqScan::new(tid)?);
    if let Some(expr) = filter {
        Ok(Box::new(Filter::new(scan, expr)))
    } else { Ok(scan) }
}

struct Project {
    input: Box<dyn Executor>,
    exprs: Vec<BoundExpr>,
}

impl Project {
    fn new(operator: Box<dyn Executor>, exprs: Vec<BoundExpr>) -> Self {
        Self { input: operator, exprs}
    }
}

impl Executor for Project {
    /// evaluates an expression or set of expressions for a given row
    fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>> {
        let Some(row) = self.input.next(store)? else { return Ok(None) };

        let vals = self.exprs.iter()
            .map(|expr| eval(&expr, &row))
            .collect::<DbResult<Vec<_>>>()?;

        Ok(Some(Row(vals)))
    }
}

struct Values(IntoIter<Vec<BoundExpr>>);

impl Values {
    fn new(exprs: Vec<Vec<BoundExpr>>) -> Self {
        Self(exprs.into_iter())
    }
}

impl Executor for Values {
    fn next(&mut self, _store: &mut Store) -> DbResult<Option<Row>> {
        let Some(exprs) = self.0.next() else { return Ok(None) };
        
        let vals = exprs.iter()
            .map(|expr| eval(&expr, &Row(Vec::new())))
            .collect::<DbResult<Vec<_>>>()?;

        Ok(Some(Row(vals)))
    }
}

struct Insert {
    input: Box<dyn Executor>,
    table: usize,
}

impl Insert {
    fn new(operator: Box<dyn Executor>, table: usize) -> Self {
        Self { input: operator, table }
    }
}

impl Executor for Insert {
    fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>> {
        let Some(row) = self.input.next(store)? else { return Ok(None) };

        let schema = &store.catalog.lookup_by_tid(self.table)?.schema;
        schema.check_row(&row)?;
        store.catalog.insert_row(self.table, &row, &mut store.pager)?;

        Ok(Some(row))
    }
}

struct Update {
    input: Box<dyn Executor>,
    table: usize,
    assignments: Vec<(usize, BoundExpr)>
}

impl Update {
    fn new(operator: Box<dyn Executor>, table: usize, assignments: Vec<(usize, BoundExpr)>) -> Self {
        Self { input: operator, table, assignments }
    }
}

impl Executor for Update {
    fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>> {
        let Some(old) = self.input.next(store)? else { return Ok(None) };

        let mut new = old.clone();
        for (id, expr) in &self.assignments {
            new.0[*id] = eval(expr, &old)?;
        }

        let schema = &store.catalog.lookup_by_tid(self.table)?.schema;
        schema.check_row(&new)?;
        let old_key = schema.gen_key(&old)?;
        let new_key = schema.gen_key(&new)?;

        if old_key == new_key {
            store.catalog.replace_row(self.table, &new, &mut store.pager)?;
        } else {
            store.catalog.remove_row(self.table, &old_key, &mut store.pager)?;
            store.catalog.insert_row(self.table, &new, &mut store.pager)?;
        }

        Ok(Some(new))
    }
}

struct Delete {
    input: Box<dyn Executor>,
    table: usize,
}

impl Delete {
    fn new(operator: Box<dyn Executor>, table: usize) -> Self {
        Self { input: operator, table }
    }
}

impl Executor for Delete {
    fn next(&mut self, store: &mut Store) -> DbResult<Option<Row>> {
        let Some(row) = self.input.next(store)? else { return Ok(None) };

        let schema = &store.catalog.lookup_by_tid(self.table)?.schema;
        let key = schema.gen_key(&row)?;

        store.catalog.remove_row(self.table, &key, &mut store.pager)?;

        Ok(Some(row))
    }
}

fn eval(expr: &BoundExpr, row: &Row) -> DbResult<Option<Value>> {
    match expr {
        BoundExpr::Column { index, .. } => Ok(row.0[*index].clone()),
        BoundExpr::Literal(v) => Ok(v.clone()),
        BoundExpr::IsNull { expr, negated } => {
            let is_null = eval(expr, row)?.is_none();
            Ok(Some(Value::Bool(is_null != *negated)))
        }
        BoundExpr::Unary { op, expr } => match eval(expr, row)? {
            Some(v) => eval_unary(op, v).map(Some),
            None => Ok(None)
        }
        BoundExpr::Binary { left, op: BOp::And, right } => eval_logic(left, right, row, false),
        BoundExpr::Binary { left, op: BOp::Or, right } => eval_logic(left, right, row, true),
        BoundExpr::Binary { left, op, right } => {
            let (Some(l), Some(r)) = (eval(left, row)?, eval(right, row)?) else { return Ok(None) };
            eval_binary(op, l, r).map(Some)
        }
    }
}

fn eval_unary(op: &UOp, value: Value) -> DbResult<Value> {
    // for info on unreachables, check Binder::bind_unary() in binder.rs
    match op {
        UOp::Neg => match value {
            Value::Int(n) => Ok(n.checked_neg().map(Value::Int).ok_or(UserErr::Math)?),
            Value::Float(n) => Ok(Value::Float(-n)),
            _ => unreachable!()
        }
        UOp::Pos => Ok(value), // Doesn't do anything right now
        UOp::Not => match value {
            Value::Bool(b) => Ok(Value::Bool(!b)),
            _ => unreachable!()
        }
    }
}

fn eval_logic(left: &BoundExpr, right: &BoundExpr, row: &Row, or: bool) -> DbResult<Option<Value>> {
    let l = as_bool(eval(left, row)?)?;
    if l == Some(or) { return Ok(Some(Value::Bool(or))) } // or returns true, and returns false
    let r = as_bool(eval(right, row)?)?;
    Ok(match (l, r) {
        (_, Some(b)) if b == or => Some(Value::Bool(or)), // basically does what l == Some(or) does
        (Some(_), Some(_)) => Some(Value::Bool(!or)), // not or because got past both checks
        _ => None,
    })
}

fn as_bool(value: Option<Value>) -> DbResult<Option<bool>> {
    match value {
        Some(Value::Bool(b)) => Ok(Some(b)),
        None => Ok(None),
        Some(_) => unreachable!()
    }
}

fn eval_binary(op: &BOp, left: Value, right: Value) -> DbResult<Value> {
    match op {
        BOp::Add | BOp::Sub | BOp::Mul | BOp::Div => arith(op, left, right),
        _ => {
            let ord = compare(&left, &right)?;
            let cmp = match op {
                BOp::Eq => ord.is_eq(),
                BOp::NotEq => ord.is_ne(),
                BOp::Lt => ord.is_lt(),
                BOp::LtEq => ord.is_le(),
                BOp::Gt => ord.is_gt(),
                BOp::GtEq => ord.is_ge(),
                _ => unreachable!()
            };
            Ok(Value::Bool(cmp))
        }
    }
}

fn arith(op: &BOp, left: Value, right: Value) -> DbResult<Value> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => {
            let out = match op {
                BOp::Add => a.checked_add(b),
                BOp::Sub => a.checked_sub(b),
                BOp::Mul => a.checked_mul(b),
                BOp::Div => a.checked_div(b),
                _ => unreachable!()
            };
            Ok(out.map(Value::Int).ok_or(UserErr::Math)?)
        }
        (Value::Uint(a), Value::Uint(b)) => {
            let out = match op {
                BOp::Add => a.checked_add(b),
                BOp::Sub => a.checked_sub(b),
                BOp::Mul => a.checked_mul(b),
                BOp::Div => a.checked_div(b),
                _ => unreachable!()
            };
            Ok(out.map(Value::Uint).ok_or(UserErr::Math)?)
        }
        (Value::Float(a), Value::Float(b)) => {
            let out = match op {
                BOp::Add => a + b,
                BOp::Sub => a - b,
                BOp::Mul => a * b,
                BOp::Div => a / b,
                _ => unreachable!()
            };
            if !out.is_finite() { return Err(UserErr::Math)? }
            Ok(Value::Float(out))
        }
        _ => Err(UserErr::Math)?
    }
}

fn compare(left: &Value, right: &Value) -> DbResult<Ordering> {
    match (left, right) {
        (Value::Int(a), Value::Int(b)) => Ok(a.cmp(b)),
        (Value::Uint(a), Value::Uint(b)) => Ok(a.cmp(b)),
        (Value::Float(a), Value::Float(b)) => Ok(a.partial_cmp(b).ok_or(UserErr::Math)?),
        (Value::Text(a), Value::Text(b)) => Ok(a.cmp(b)),
        (Value::Bool(a), Value::Bool(b)) => Ok(a.cmp(b)),
        (Value::Blob(a), Value::Blob(b)) => Ok(a.cmp(b)),
        _ => unreachable!()
    }
}
