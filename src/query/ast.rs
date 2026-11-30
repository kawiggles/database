use crate::{
    errors::{QueryErr, QueryResult},
    query::lexer::Token,
    store::relation::schema::Type,
};

#[derive(Debug, PartialEq)]
pub enum Statement {
    Create(Create),
    Drop(Drop),
    Select(Select),
    Insert(Insert),
    Update(Update),
    Delete(Delete),
}

#[derive(Debug, PartialEq)]
pub(super) struct Create {
    pub(super) name: String,
    pub(super) columns: Vec<Definition>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Drop {
    pub(super) table: TableRef,
}

#[derive(Debug, PartialEq)]
pub(super) struct Select {
    pub(super) projections: Vec<Projection>,
    pub(super) table: TableRef,
    pub(super) filter: Option<Expr>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Insert {
    pub(super) table: TableRef,
    pub(super) columns: Vec<String>,
    pub(super) values: Vec<Vec<Expr>>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Update {
    pub(super) table: TableRef,
    pub(super) assignments: Vec<Assignment>,
    pub(super) filter: Option<Expr>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Delete {
    pub(super) table: TableRef,
    pub(super) filter: Option<Expr>,
}

#[derive(Debug, PartialEq)]
pub(super) enum Expr {
    Literal(Literal),
    ColumnRef { qualifier: Option<String>, column: String },
    Binary { left: Box<Expr>, operator: BOp, right: Box<Expr> },
    Unary { operator: UOp, expr: Box<Expr> },
    IsNull { expr: Box<Expr>, negated: bool },
}

impl Expr {
    pub(super) fn default_name(&self) -> String {
        match self {
            Expr::ColumnRef { column, .. } => column.clone(),
            _ => "?column?".into()
        }
    }
}

#[derive(Debug, PartialEq)]
pub(super) enum Literal {
    Str(String),
    Int(isize),
    Float(f64),
    Bool(bool),
    Null,
}

#[derive(Debug, PartialEq)]
pub(super) enum Projection {
    Wildcard,
    QualifiedWildcard(String),
    Expr { expr: Expr, alias: Option<String> },
}

#[derive(Debug, PartialEq)]
pub(super) struct TableRef {
    pub(super) name: String,
    pub(super) alias: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Op {
    U(UOp),
    B(BOp),
}

#[derive(Debug, PartialEq)]
pub(super) enum BOp { Eq, NotEq, Lt, Gt, LtEq, GtEq, And, Or, Add, Sub, Mul, Div }

#[derive(Debug, PartialEq)]
pub(super) enum UOp { Not, Neg, Pos }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Prec { Lowest, Or, And, Not, Is, Cmp, Add, Mul, Neg }

#[derive(Debug, PartialEq)]
pub(super) struct Assignment {
    pub(super) column: String,
    pub(super) val: Box<Expr>,
}

#[derive(Debug, PartialEq)]
pub(super) struct Definition {
    pub(super) name: String,
    pub(super) ty: Type,
    pub(super) primary: bool,
    pub(super) not_null: bool,
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Parser { tokens, pos: 0 }
    }

    /// Use if the next token is optional
    fn peek(&self) -> &'a Token {
        &self.tokens.get(self.pos).expect("Advanced past eof parsing tokens")
    }

    fn peek_n(&self, n: usize) -> &'a Token {
        &self.tokens.get(self.pos + n).expect("Advanced past eof parsing tokens")
    }

    /// Use to consume a peeked token
    fn advance(&mut self) -> Token {
        let t = self.tokens.get(self.pos).expect("Advanced past eof parsing tokens").clone();
        self.pos += 1;
        t
    }

    /// Use if a statement has a required token
    fn expect(&mut self, expected: &Token) -> QueryResult<()> {
        let token = self.advance();
        if &token == expected { Ok(()) } else {
            Err(QueryErr::UnexpectedToken {
                found: token,
                expected: format!("{}", expected)
            })
        }
    }

    /// Used specifically to check for and consume an Ident token
    fn expect_ident(&mut self) -> QueryResult<String> {
        match self.advance() {
            Token::Ident(ident) => Ok(ident),
            other => Err(QueryErr::UnexpectedToken {
                found: other.clone(),
                expected: "an identifier".into()
            }),
        }
    }
    
    fn at_qualified_wildcard(&mut self) -> bool {
        matches!(
            (self.peek_n(0), self.peek_n(1), self.peek_n(2)),
            (Token::Ident(_), Token::Dot, Token::Star)
        )
    }

    fn parse_statement(&mut self) -> QueryResult<Statement> {
        match self.peek() { // This drives me insane
            Token::Create   => Ok(Statement::Create(self.parse_create()?)), // 75 characters
            Token::Drop     => Ok(Statement::Drop(self.parse_drop()?)), // 71 FUCKING CHARACTERS
            Token::Select   => Ok(Statement::Select(self.parse_select()?)), // 75 characters
            Token::Insert   => Ok(Statement::Insert(self.parse_insert()?)), // 75 characters
            Token::Update   => Ok(Statement::Update(self.parse_update()?)), // 75 characters
            Token::Delete   => Ok(Statement::Delete(self.parse_delete()?)), // 75 characters
            other => Err(QueryErr::UnexpectedToken {
                found: other.clone(),
                expected: "CREATE, DROP, SELECT, INSERT, UPDATE, or DELETE".into()
            }),
        }
    }

    fn parse_create(&mut self) -> QueryResult<Create> {
        self.expect(&Token::Create)?;
        self.expect(&Token::Table)?;
        let name = self.expect_ident()?;

        self.expect(&Token::LParen)?;
        let columns = self.parse_definitions()?;
        self.expect(&Token::RParen)?;

        Ok(Create { name, columns })
    }

    fn parse_drop(&mut self) -> QueryResult<Drop> {
        self.expect(&Token::Drop)?;
        self.expect(&Token::Table)?;
        Ok(Drop { table: self.parse_table_ref()? })
    }

    fn parse_select(&mut self) -> QueryResult<Select> {
        self.expect(&Token::Select)?;
        let projections = self.parse_projections()?;
        self.expect(&Token::From)?;
        let table = self.parse_table_ref()?;
        let filter = self.parse_filter()?;

        Ok(Select { projections, table, filter })
    }

    fn parse_insert(&mut self) -> QueryResult<Insert> {
        self.expect(&Token::Insert)?;
        self.expect(&Token::Into)?;
        let table = self.parse_table_ref()?;

        self.expect(&Token::LParen)?;
        let columns = self.parse_ident_list()?;
        self.expect(&Token::RParen)?;

        self.expect(&Token::Values)?;
        let values = self.parse_values()?;

        Ok(Insert { table, columns, values })
    }

    fn parse_update(&mut self) -> QueryResult<Update> {
        self.expect(&Token::Update)?;
        let table = self.parse_table_ref()?;
        self.expect(&Token::Set)?;
        let assignments = self.parse_assignments()?;
        let filter = self.parse_filter()?;
        
        Ok(Update { table, assignments, filter })
    }

    fn parse_delete(&mut self) -> QueryResult<Delete> {
        self.expect(&Token::Delete)?;
        self.expect(&Token::From)?;
        let table = self.parse_table_ref()?;
        let filter = self.parse_filter()?;

        Ok(Delete { table, filter })
    }

    fn parse_filter(&mut self) -> QueryResult<Option<Expr>> {
        if self.peek() == &Token::Where {
            self.advance();
            Ok(Some(self.parse_expr()?))
        } else {
            Ok(None)
        }
    }

    fn parse_definitions(&mut self) -> QueryResult<Vec<Definition>> {
        let mut columns = vec![self.parse_definition()?];

        while self.peek() == &Token::Comma {
            self.advance();
            columns.push(self.parse_definition()?);
        }

        Ok(columns)
    }

    fn parse_definition(&mut self) -> QueryResult<Definition> {
        let name = self.expect_ident()?;

        let ty = match self.expect_ident()?.as_str() {
            "bool"  => Type::Bool,
            "int"   => Type::Int,
            "uint"  => Type::Uint,
            "float" => Type::Float,
            "text"  => Type::Text,
            "blob"  => Type::Blob,
            other   => return Err(QueryErr::UnknownType(other.into()))
        };

        let mut primary = false;
        let mut not_null = false;

        loop {
            match self.peek() {
                Token::Primary => {
                    self.advance();
                    self.expect(&Token::Key)?;
                    primary = true;
                },
                Token::Not => {
                    self.advance();
                    self.expect(&Token::Null)?;
                    not_null = true;
                },
                Token::Comma | Token::RParen => break,
                other => return Err(QueryErr::UnexpectedToken {
                    found: other.clone(),
                    expected: "PRIMARY KEY, NOT NULL, ',', or ')'".into(),
                }),
            }
        }

        Ok(Definition { name, ty, primary, not_null })
    }

    fn parse_table_ref(&mut self) -> QueryResult<TableRef> {
        let name = self.expect_ident()?;
        if self.peek() == &Token::As {
            self.advance();
            let alias = self.expect_ident()?;
            Ok(TableRef { name, alias: Some(alias) })
        } else {
            Ok(TableRef { name, alias: None })
        }
    }

    fn parse_projections(&mut self) -> QueryResult<Vec<Projection>> {
        let mut items = vec![self.parse_projection()?];

        while self.peek() == &Token::Comma {
            self.advance();
            items.push(self.parse_projection()?);
        }

        Ok(items)
    }

    fn parse_projection(&mut self) -> QueryResult<Projection> {
        if self.peek() == &Token::Star {
            self.advance();
            return Ok(Projection::Wildcard);
        }

        if self.at_qualified_wildcard() {
            let ident = self.expect_ident()?;
            self.expect(&Token::Dot)?;
            self.expect(&Token::Star)?;
            return Ok(Projection::QualifiedWildcard(ident));
        }

        let expr = self.parse_expr()?;

        let alias = if self.peek() == &Token::As {
            self.advance();
            Some(self.expect_ident()?)
        } else { None };

        Ok(Projection::Expr { expr, alias })
    }

    fn parse_ident_list(&mut self) -> QueryResult<Vec<String>> {
        let mut idents = vec![self.expect_ident()?];

        while self.peek() == &Token::Comma {
            self.advance();
            idents.push(self.expect_ident()?);
        }

        Ok(idents)
    }

    fn parse_values(&mut self) -> QueryResult<Vec<Vec<Expr>>> {
        let mut rows = vec![self.parse_row()?];

        while self.peek() == &Token::Comma {
            self.advance();
            rows.push(self.parse_row()?);
        }

        Ok(rows)
    }

    fn parse_row(&mut self) -> QueryResult<Vec<Expr>> {
        self.expect(&Token::LParen)?;

        let mut row = vec![self.parse_expr()?];
        while self.peek() == &Token::Comma {
            self.advance();
            row.push(self.parse_expr()?);
        }

        self.expect(&Token::RParen)?;
        Ok(row)
    }

    fn parse_assignments(&mut self) -> QueryResult<Vec<Assignment>> {
        let mut assignments = vec![self.parse_assignment()?];

        while self.peek() == &Token::Comma {
            self.advance();
            assignments.push(self.parse_assignment()?);
        }

        Ok(assignments)
    }

    fn parse_assignment(&mut self) -> QueryResult<Assignment> {
        let column = self.expect_ident()?;
        self.expect(&Token::Eq)?;
        let val = self.parse_expr()?;

        Ok(Assignment {
            column: column,
            val: Box::new(val),
        })
    }

    fn parse_expr(&mut self) -> QueryResult<Expr> {
        self.parse_expr_prec(Prec::Lowest)
    }

    // Pratt parsing begins here
    fn parse_expr_prec(&mut self, min: Prec) -> QueryResult<Expr> {
        // first evaluate prefix (unary) operators
        let mut lhs = if let Some((op, prec)) = self.prefix_op() {
            self.advance();
            let operand = self.parse_expr_prec(prec)?;
            Expr::Unary { operator: op, expr: Box::new(operand) }
        } else {
            self.parse_primary()?
        };

        // second evaluate infix operators
        loop {
            // IS NULL is the sole postfix operator
            if self.peek() == &Token::Is {
                if Prec::Is <= min { break }
                self.advance();
                let negated = self.peek() == &Token::Not;
                if negated { self.advance(); }
                self.expect(&Token::Null)?;
                lhs = Expr::IsNull { expr: Box::new(lhs), negated };
                continue;
            }

            let Some((op, prec)) = self.infix_op() else { break };
            if prec <= min { break }
            self.advance();
            let rhs = self.parse_expr_prec(prec)?;
            lhs = Expr::Binary { left: Box::new(lhs), operator: op, right: Box::new(rhs) }
        }

        Ok(lhs)
    }

    fn prefix_op(&self) -> Option<(UOp, Prec)> {
        match self.peek() {
            Token::Not      => Some((UOp::Not, Prec::Not)),
            Token::Minus    => Some((UOp::Neg, Prec::Neg)),
            Token::Plus     => Some((UOp::Pos, Prec::Neg)),
            _               => None
        }
    }

    fn infix_op(&self) -> Option<(BOp, Prec)> {
        match self.peek() {
            Token::Or       => Some((BOp::Or, Prec::Or)),
            Token::And      => Some((BOp::And, Prec::And)),
            Token::Eq       => Some((BOp::Eq, Prec::Cmp)),
            Token::NotEq    => Some((BOp::NotEq, Prec::Cmp)),
            Token::Lt       => Some((BOp::Lt, Prec::Cmp)),
            Token::LtEq     => Some((BOp::LtEq, Prec::Cmp)),
            Token::Gt       => Some((BOp::Gt, Prec::Cmp)),
            Token::GtEq     => Some((BOp::GtEq, Prec::Cmp)),
            Token::Plus     => Some((BOp::Add, Prec::Add)),
            Token::Minus    => Some((BOp::Sub, Prec::Add)),
            Token::Star     => Some((BOp::Mul, Prec::Mul)),
            Token::Slash    => Some((BOp::Div, Prec::Mul)),
            _               => None
        }
    }

    fn parse_primary(&mut self) -> QueryResult<Expr> {
        match self.advance() {
            Token::IntLiteral(i) => Ok(Expr::Literal(Literal::Int(i))),
            Token::FloatLiteral(f) => Ok(Expr::Literal(Literal::Float(f))),
            Token::StringLiteral(s) => Ok(Expr::Literal(Literal::Str(s))),
            Token::True => Ok(Expr::Literal(Literal::Bool(true))),
            Token::False => Ok(Expr::Literal(Literal::Bool(false))),
            Token::Null => Ok(Expr::Literal(Literal::Null)),
            Token::Ident(n) => {
                let mut column = n;
                let mut qualifier = None;
                if self.peek() == &Token::Dot {
                    self.advance();
                    qualifier = Some(column);
                    column = self.expect_ident()?;
                }
                Ok(Expr::ColumnRef { qualifier, column })
            },
            Token::LParen => {
                let inner = self.parse_expr()?;
                self.expect(&Token::RParen)?;
                Ok(inner)
            },
            other => Err(QueryErr::UnexpectedToken {
                found: other,
                expected: "literal, column reference, or '('".to_string(),
            })
        }
    }
    
}

pub fn make_ast(tokens: Vec<Token>) -> QueryResult<Statement> {
    // TODO: Multiline processing loop, this will be complicated
    let mut parser = Parser::new(&tokens);
    let stmt = parser.parse_statement()?;
    parser.expect(&Token::Semicolon)?;
    Ok(stmt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::ast::{Expr};

    fn int(n: isize) -> Expr {
        Expr::Literal(Literal::Int(n))
    }

    fn str_(s: &str) -> Expr {
        Expr::Literal(Literal::Str(s.to_string()))
    }

    fn col(c: &str) -> Expr {
        Expr::ColumnRef { qualifier: None, column: c.to_string() }
    }

    fn bin(left: Expr, op: BOp, right: Expr) -> Expr {
        Expr::Binary { left: Box::new(left), operator: op, right: Box::new(right) }
    }

    fn not_(e: Expr) -> Expr {
        Expr::Unary { operator: UOp::Not, expr: Box::new(e) }
    }

    #[test]
    fn basic_expr() {
        let tokens = vec![
            Token::Ident("name".to_string()),
            Token::NotEq,
            Token::StringLiteral("Falco".to_string()),
            Token::Eof,
        ];
        let mut parser = Parser::new(&tokens);

        let expected = bin(col("name"), BOp::NotEq, str_("Falco"));

        assert_eq!(parser.parse_expr().unwrap(), expected);
    }

    #[test]
    fn and_vs_or_binding() {
        let tokens = vec![
            Token::Ident("age".to_string()), Token::Eq, Token::IntLiteral(1),
            Token::Or,
            Token::Ident("age".to_string()), Token::Eq, Token::IntLiteral(2),
            Token::And,
            Token::Ident("age".to_string()), Token::Eq, Token::IntLiteral(3),
            Token::Eof,
        ];
        let mut parser = Parser::new(&tokens);

        let expected = bin(
            bin(col("age"), BOp::Eq, int(1)),
            BOp::Or,
            bin(bin(col("age"), BOp::Eq, int(2)), BOp::And, bin(col("age"), BOp::Eq, int(3))),
        );

        assert_eq!(parser.parse_expr().unwrap(), expected);
    }

    #[test]
    fn not_vs_and_binding() {
        let tokens = vec![
            Token::Not,
            Token::Ident("cost".to_string()), Token::Eq, Token::IntLiteral(5),
            Token::And,
            Token::Ident("cost".to_string()), Token::Gt, Token::IntLiteral(2),
            Token::Eof,
        ];
        let mut parser = Parser::new(&tokens);

        let expected = bin(
            not_(bin(col("cost"), BOp::Eq, int(5))),
            BOp::And,
            bin(col("cost"), BOp::Gt, int(2)),
        );

        assert_eq!(parser.parse_expr().unwrap(), expected);
    }

    #[test]
    fn basic_create_table() {
        let tokens = vec![
            Token::Create, Token::Table, Token::Ident("users".into()),
            Token::LParen,
            Token::Ident("id".into()), Token::Ident("uint".into()), Token::Primary, Token::Key,
            Token::Comma,
            Token::Ident("name".into()), Token::Ident("text".into()), Token::Not, Token::Null,
            Token::RParen, Token::Eof
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Create {
            name: "users".into(),
            columns: vec![
                Definition { name: "id".into(), ty: Type::Uint, primary: true, not_null: false },
                Definition { name: "name".into(), ty: Type::Text, primary: false, not_null: true },
            ],
        };

        assert_eq!(parser.parse_create().unwrap(), expected);
    }

    #[test]
    fn basic_drop_table() {
        let tokens = vec![
            Token::Drop, Token::Table, Token::Ident("users".into()), Token::Eof
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Drop { table: TableRef { name: "users".into(), alias: None } };
        assert_eq!(parser.parse_drop().unwrap(), expected);
    }

    #[test]
    fn basic_select() {
        let tokens = vec![
            Token::Select, Token::Star,
            Token::From, Token::Ident("table".into()),
            Token::Eof,
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Select {
            projections: vec![Projection::Wildcard],
            table: TableRef { name: "table".to_string(), alias: None },
            filter: None,
        };

        assert_eq!(parser.parse_select().unwrap(), expected);
    }

    #[test]
    fn filter_select() {
        let tokens = vec![
            Token::Select, Token::Ident("col2".into()),Token::Comma, Token::Ident("col1".into()),
            Token::From, Token::Ident("table".to_string()), Token::As, Token::Ident("t".into()),
            Token::Where, Token::LParen,
            Token::Ident("status".into()), Token::Eq, Token::StringLiteral("active".into()),
            Token::Or,
            Token::Ident("status".into()), Token::NotEq, Token::StringLiteral("banned".into()),
            Token::RParen,
            Token::Eof,
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Select {
            projections: vec![
                Projection::Expr { expr: col("col2"), alias: None },
                Projection::Expr { expr: col("col1"), alias: None },
            ],
            table: TableRef{ name: "table".to_string(), alias: Some("t".into()) },
            filter: Some(bin(
                    bin(col("status"), BOp::Eq, str_("active")),
                    BOp::Or,
                    bin(col("status"), BOp::NotEq, str_("banned"))
            ))
        };

        assert_eq!(parser.parse_select().unwrap(), expected);
    }

    #[test]
    fn dotted_alias_select() {
        let tokens = vec![
            Token::Select, Token::Ident("users".into()), Token::Dot, Token::Ident("names".into()),
            Token::As, Token::Ident("u".into()),
            Token::From, Token::Ident("table".into()),
            Token::Eof,
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Select {
            projections: vec![Projection::Expr {
                expr: Expr::ColumnRef { qualifier: Some("users".into()), column: "names".into() },
                alias: Some("u".into())
            }],
            table: TableRef { name: "table".into(), alias: None },
            filter: None,
        };

        assert_eq!(parser.parse_select().unwrap(), expected);
    }

    #[test]
    fn basic_insert() {
        let tokens = vec![
            Token::Insert, Token::Into, Token::Ident("users".into()), Token::LParen,
            Token::Ident("id".into()), Token::Comma, Token::Ident("name".into()), Token::RParen,
            Token::Values, Token::LParen, 
            Token::IntLiteral(1), Token::Comma, Token::StringLiteral("bob".into()),
            Token::RParen, Token::Comma, Token::LParen,
            Token::IntLiteral(2), Token::Comma, Token::StringLiteral("bill".into()),
            Token::RParen, Token::Eof
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Insert {
            table: TableRef { name: "users".into(), alias: None },
            columns: vec!["id".into(), "name".into()],
            values: vec![
                vec![int(1), str_("bob")],
                vec![int(2), str_("bill")],
            ],
        };

        assert_eq!(parser.parse_insert().unwrap(), expected);
    }

    #[test]
    fn basic_update() {
        let tokens = vec![
            Token::Update, Token::Ident("users".into()),
            Token::Set, Token::Ident("name".into()), Token::Eq, Token::StringLiteral("Bob".into()),
            Token::Where, Token::Ident("id".into()), Token::Eq, Token::IntLiteral(1),
            Token::Eof
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Update {
            table: TableRef { name: "users".into(), alias: None },
            assignments: vec![Assignment { column: "name".into(), val: Box::new(str_("Bob")), }],
            filter: Some(bin(col("id"), BOp::Eq, int(1))),
        };

        assert_eq!(parser.parse_update().unwrap(), expected);
    }

    #[test]
    fn basic_delete() {
        let tokens = vec![
            Token::Delete, Token::From, Token::Ident("users".into()),
            Token::Where, Token::Ident("id".into()), Token::Eq, Token::IntLiteral(1),
            Token::Eof
        ];
        let mut parser = Parser::new(&tokens);

        let expected = Delete {
            table: TableRef { name: "users".into(), alias: None },
            filter: Some(bin(col("id"), BOp::Eq, int(1))),
        };

        assert_eq!(parser.parse_delete().unwrap(), expected);
    }
}
