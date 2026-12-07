use std::{
    io::Read,
    str::from_utf8,
    fmt::Display,
};

use crate::{
    errors::{StoreResult, StoreErr, TableDefErr, UserResult},
    store::value::Value,
};

use super::{
    Row
};

#[repr(u8)]
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum Type {
    Bool = 0,
    Int = 1,
    Uint = 2,
    Float = 3,
    Text = 4,
    Blob = 5,
}

impl Type {
    /// Converts a type to an OID and size defined by postgresql
    pub fn to_type_id(&self) -> (i32, i16) {
        match self {
            Self::Bool => (16, 1),      // bool
            Self::Int => (20, 8),       // int8
            Self::Uint => (1700, -1),   // numeric (only way to make a u64 fit)
            Self::Float => (701, 8),    // float 8
            Self::Text => (25, -1),     // text
            Self::Blob => (17, -1),     // bytea
        }
    }
}

impl Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Bool => write!(f, "bool"),
            Self::Int => write!(f, "int"),
            Self::Uint => write!(f, "uint"),
            Self::Text => write!(f, "string"),
            Self::Blob => write!(f, "bytes"),
            Self::Float => write!(f, "float"),
        }
    }
}

impl TryFrom<usize> for Type {
    type Error = StoreErr;

    fn try_from(value: usize) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Type::Bool),
            1 => Ok(Type::Int),
            2 => Ok(Type::Uint),
            3 => Ok(Type::Float),
            4 => Ok(Type::Text),
            5 => Ok(Type::Blob),
            _ => Err(StoreErr::UnexpectedType)
        }
    }
}


#[derive(Debug, PartialEq, Clone)]
pub struct ColumnDef {
    pub name: String,
    pub ty: Type,
    pub is_key: bool,
    pub nullable: bool,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Column {
    pub tid: usize,
    pub attnum: usize,
    pub name: String,
    pub ty: Type,
    pub is_key: bool,
    pub nullable: bool,
    pub is_dead: bool,
}

impl From<&Column> for Row {
    fn from(col: &Column) -> Self {
        Self(vec![
            Some(Value::Uint(col.tid)),
            Some(Value::Uint(col.attnum)),
            Some(Value::Text(col.name.clone())),
            Some(Value::Uint(col.ty as usize)),
            Some(Value::Bool(col.is_key)),
            Some(Value::Bool(col.nullable)),
            Some(Value::Bool(col.is_dead)),
        ])
    }
}

impl TryFrom<Row> for Column {
    type Error = StoreErr;

    fn try_from(row: Row) -> Result<Self, Self::Error> {
        Ok(Self {
            tid: row.field(0)?,
            attnum: row.field(1)?,
            name: row.field(2)?,
            ty: row.field(3)?,
            is_key: row.field(4)?,
            nullable: row.field(5)?,
            is_dead: row.field(6)?,
        })
    }
}

#[derive(Debug, PartialEq, Clone)]
pub struct Schema(pub Vec<Column>);

// TODO: for future optimization: use split on the bytestream instead of reading to reduce copying
impl Schema {

    /// Used to generate Schemas for the catalog's hardcoded tables
    pub fn from_static(cols: &[(&str, Type, bool)], tid: usize) -> Self {
        Self(cols.iter().enumerate().map(|(i, &(name, ty, is_key))| Column {
            tid,
            attnum: i,
            name: name.into(),
            ty,
            is_key,
            nullable: false,
            is_dead: false,
        }).collect())
    }

    pub fn new(defs: Vec<ColumnDef>, tid: usize) -> Self {
        Self(defs.into_iter().enumerate()
            .map(|(attnum, d)| Column {
                tid, attnum,
                name: d.name, ty: d.ty, is_key: d.is_key, nullable: d.nullable,
                is_dead: false
            }).collect())
    }

    /// Generates a key for a row using this schema
    pub fn gen_key(&self, row: &Row) -> StoreResult<String> {
        self.0.iter().enumerate()
            .filter(|(_, col)| col.is_key)
            .map(|(i, _)| row.0.get(i)
                .ok_or(StoreErr::BadColIndex(i))?
                .as_ref()
                .ok_or(StoreErr::NullField(i))?
                .as_key())
            .collect()
    }

    pub fn find(&self, name: &str) -> Option<(usize, &Column)> {
        self.0.iter().enumerate().find(|(_, c)| !c.is_dead && c.name == name)
    }

    /// checks that any updated rows do not include NULL value in NOT NULL columns
    pub fn check_row(&self, row: &Row) -> StoreResult<()> {
        for (col, val) in self.0.iter().zip(row.0.iter()) {
            if val.is_none() && !col.nullable && !col.is_dead {
                return Err(StoreErr::NullWrite(col.name.clone()));
            }
        }
        Ok(())
    }

    pub fn decode(&self, mut row_bytes: &[u8]) -> StoreResult<Row> {
        let mut vals: Vec<Option<Value>> = Vec::with_capacity(self.0.len());

        let mut bitmap = vec![0u8; self.0.len().div_ceil(8)];
        row_bytes.read_exact(&mut bitmap)?;

        for (i, col) in self.0.iter().enumerate() {
            if bm_nullable(&bitmap, i) {
                vals.push(None);
                continue;
            }

            match col.ty {
                Type::Bool => {
                    let mut buf = [0u8; 1];
                    row_bytes.read_exact(&mut buf)?;
                    // TODO: this is terrible, add an error
                    let val = if u8::from_le_bytes(buf) == 1 { true } else { false };
                    vals.push(Some(Value::Bool(val)));
                },
                Type::Int => {
                    let mut buf = [0u8; 8];
                    row_bytes.read_exact(&mut buf)?;
                    let val = isize::from_le_bytes(buf);
                    vals.push(Some(Value::Int(val)));
                },
                Type::Uint => {
                    let mut buf = [0u8; 8];
                    row_bytes.read_exact(&mut buf)?;
                    let val = usize::from_le_bytes(buf);
                    vals.push(Some(Value::Uint(val)));
                },
                Type::Float => {
                    let mut buf = [0u8; 8];
                    row_bytes.read_exact(&mut buf)?;
                    let val = f64::from_le_bytes(buf);
                    vals.push(Some(Value::Float(val)));
                },
                Type::Text => {
                    let mut buf = [0u8; 4];
                    row_bytes.read_exact(&mut buf)?;
                    let len = u32::from_le_bytes(buf);
                    let mut buf: Vec<u8> = vec![0; len as usize];
                    row_bytes.read_exact(&mut buf)?;
                    let val: String = from_utf8(&buf)?.into();
                    vals.push(Some(Value::Text(val)));
                },
                Type::Blob => {
                    let mut buf = [0u8; 4];
                    row_bytes.read_exact(&mut buf)?;
                    let len = u32::from_le_bytes(buf);
                    let mut buf: Vec<u8> = vec![0; len as usize];
                    row_bytes.read_exact(&mut buf)?;
                    vals.push(Some(Value::Blob(buf)));
                },
            }
        }

        Ok(Row(vals))
    }

    // TODO: check values here instead of outside of function
    pub fn encode(&self, entries: &Row) -> StoreResult<Vec<u8>> {
        let mut bytes: Vec<u8> = Vec::new();
        let mut bitmap = vec![0u8; self.0.len().div_ceil(8)];

        for (i, entry) in entries.0.iter().enumerate() {
            if let Some(val) = entry {
                match val {
                    Value::Bool(x) => bytes.push(*x as u8),
                    Value::Int(x) => bytes.extend_from_slice(&x.to_le_bytes()),
                    Value::Uint(x) => bytes.extend_from_slice(&x.to_le_bytes()),
                    Value::Float(x) => bytes.extend_from_slice(&x.to_le_bytes()),
                    Value::Text(x) => {
                        bytes.extend_from_slice(&(x.len() as u32).to_le_bytes());
                        bytes.extend_from_slice(x.as_bytes());
                    },
                    Value::Blob(x) => {
                        bytes.extend_from_slice(&(x.len() as u32).to_le_bytes());
                        bytes.extend_from_slice(&x);
                    },
                }
            } else {
                bm_set_null(&mut bitmap, i);
            }
        }

        Ok(bitmap.into_iter().chain(bytes).collect())
    }

    /// Ensures that a defined schema can properly generate B+ tree keys
    pub fn validate(&self) -> UserResult<()> {
        let mut key_exists = false;
        let mut text_key_appeared = false;

        for col in self.0.iter() {
            if col.is_key {
                key_exists = true;

                if text_key_appeared {
                    return Err(TableDefErr::NonEndingTextKey)?;
                }

                if col.ty == Type::Blob || col.ty == Type::Float {
                    return Err(TableDefErr::NonKeyableType)?;
                } else if col.ty == Type::Text {
                    text_key_appeared = true;
                }
            }
        }

        if !key_exists {
            return Err(TableDefErr::NoKey)?;
        }

        Ok(())
    }
}

fn bm_nullable(map: &[u8], col: usize) -> bool {
    map[col / 8] & (1 << (col % 8)) != 0
}

fn bm_set_null(map: &mut [u8], col: usize) {
    map[col / 8] |= 1 << (col % 8);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_decode_schema_roundtrip() {
        let schema = Schema::from_static(&[
            ("bool", Type::Bool, false),
            ("int", Type::Int, true),
            ("uint", Type::Uint, false),
            ("float", Type::Float, false),
            ("text", Type::Text, false),
            ("blob", Type::Blob, false),
            ("null", Type::Text, false),
        ], 5);

        let vals: Row = Row(vec![
            Some(Value::Bool(true)),
            Some(Value::Int(-4)),
            Some(Value::Uint(4)),
            Some(Value::Float(5.5)),
            Some(Value::Text("this is text".into())),
            Some(Value::Blob(vec![b'h', b'i'])),
            None
        ]);

        let encoded = schema.encode(&vals).unwrap();
        assert_eq!(vals, schema.decode(&encoded).unwrap());
    }

    #[test]
    fn schema_validation() {
        let bad_schema1 = Schema::from_static(&[
            ("a bool", Type::Bool, false),
            ("key val", Type::Text, true),
            ("a num", Type::Int, true),
        ], 1);
        assert!(bad_schema1.validate().is_err());

        let bad_schema2 = Schema::from_static(&[
            ("a bool", Type::Bool, false),
            ("key val", Type::Text, false),
            ("a num", Type::Int, false),
        ], 1);
        assert!(bad_schema2.validate().is_err());

        let bad_schema3 = Schema::from_static(&[
            ("a bool", Type::Bool, false),
            ("key val", Type::Float, true),
            ("a num", Type::Int, false),
        ], 1);
        assert!(bad_schema3.validate().is_err());

        let good_schema = Schema::from_static(&[
            ("a bool", Type::Bool, false),
            ("key val", Type::Text, true),
            ("a num", Type::Int, false),
        ], 1);
        assert!(good_schema.validate().is_ok());
    }
}
