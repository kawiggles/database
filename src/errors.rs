use thiserror::Error;
use std::{
    io,
    fs::File,
};
use log::LevelFilter;
use simplelog::{WriteLogger, Config};

use crate::{
    tcp::response::Response,
    query::{
        lexer::Token,
        ast::Op,
    },
    store::{
        pager::{PageType, PageId},
        relation::schema::Type,
    },
};

pub fn init_logs() {
    WriteLogger::init(
        LevelFilter::Info,
        Config::default(),
        File::create("db.log").unwrap()
    ).unwrap();
}

#[derive(Error, Debug)]
pub enum DbErr {
    #[error("Tcp Error: {0}")]
    TcpErr(#[from] TcpErr),
    #[error("Store Error: {0}")]
    StoreErr(#[from] StoreErr),
    #[error("User Error: {0}")]
    UserErr(#[from] UserErr),
}

pub type DbResult<T> = std::result::Result<T, DbErr>;

#[derive(Error, Debug)]
pub enum TcpErr {
    #[error("Error encountered when decoding incoming message")]
    TryFromIntError(#[from] std::num::TryFromIntError),
    #[error("Error when matching startup code")]
    StartupMessageError,
    #[error("Incoming message has an unrecognized type")]
    BadMessageType,
    #[error("Error processing query bytes")]
    FromUtf8Error(#[from] std::string::FromUtf8Error),
    #[error("I/O error occurred: {0}")]
    IOErr(#[from] io::Error),
    #[error("Client disconnected unexpectedly")]
    ClientDisconnected
}

pub type TcpResult<T> = std::result::Result<T, TcpErr>;

#[derive(Error, Debug)]
pub enum StoreErr {
    #[error("Filetype does not match kawikadb filetype")]
    BadFile,
    #[error("Page read overflow")]
    ReadOverflow,
    #[error("I/O error occurred: {0}")]
    IOErr(#[from] io::Error),
    #[error("The Store RwLock was poisoned")]
    PoisonError,
    #[error("Unexpected EOF encountered while attempting to read {0}")]
    Eof(&'static str),
    #[error("Unexpected pagetype {0:?} encountered")]
    UnexpectedPagetype(PageType),
    #[error("Unknown PageType {0} encountered")]
    UnknownPagetype(u8),
    #[error("An error was encounted with the b+ tree")]
    TreeErr(#[from] TreeErr),
    #[error("Non-utf-8 char found in query")]
    NonUtf8(#[from] std::str::Utf8Error),
    #[error("Slot read went out of bounds of page bytes, offset was {}, len was {}", offset, len)]
    SlotOOB {
        offset: usize,
        len: usize,
    },
    #[error("Attempted slot write resulted in overflow, page was {}, len was {}, pagetype was {:?}", page, len, pagetype)]
    SlotOverwrite {
        page: PageId,
        len: usize,
        pagetype: PageType,
    },
    #[error("Attempted to deserialize pagetype {:?} at pageid {} with 0 slots", pagetype, page)]
    EmptyPage {
        page: PageId,
        pagetype: PageType,
    },
    #[error("Attempted to read slot {} of datapage {}, but no slot was found.", slot, page)]
    DatapageNoSlotData {
        page: PageId,
        slot: u16,
    },
    #[error("Unexpected value type indicator")]
    UnexpectedType,
    #[error("Failed to decode AttrRow at field {0}")]
    NullField(usize),
    #[error("Attempted to index out of bounds column {0}")]
    BadColIndex(usize),
    #[error("PageId of zero detected, that's illegal")]
    PageIdZero,
    #[error("Error encountered attempting to convert a Value type, expected {0:?}")]
    TypeErr(Type),
    #[error("No schema found for TID {0}")]
    NoSchema(usize),
    #[error("Value cannot be converted into a b+ tree key")]
    NotKeyable,
    #[error("Class catalog table missing!!!!")]
    NoClass,
    #[error("Attribute catalog table missing!!!!")]
    NoAttr,
    #[error("Attempted to write NULL value to NOT NULL column {0}")]
    NullWrite(String),
}

pub type StoreResult<T> = std::result::Result<T, StoreErr>;

#[derive(Error, Debug)]
pub enum TreeErr {
    #[error("Tree is empty")]
    Empty,
    #[error("Less than 2 children in root node")]
    RootTooFewChildren,
    #[error("Leaf node keys not sorted")]
    LeafKeysBadSeq,
    #[error("Branch node found in Leaf node sequence")]
    BranchInLeafSeq,
    #[error("Page {0} has unsorted keys")]
    NodeKeySeqErr(PageId),
    #[error("Node {0} has an incorrect number of keys or children")]
    KeyChildDesync(PageId),
    #[error("Node {0} has an incorrect number of keys given the tree order")]
    KeyCountErr(PageId),
    #[error("Leaf {0} has an incorrect number of keys and values")]
    KeyValueDesync(PageId),
    #[error("Leaf {0} found at incorrect tree depth")]
    LeafBadDepth(PageId),
    #[error("Page {0} has an out-of-bounds key")]
    KeyOOB(PageId),
    #[error("Page {0} is underflowing")]
    PageUnderflow(PageId),
}
pub type TreeResult<T> = std::result::Result<T, TreeErr>;

#[derive(Error, Debug)]
pub enum TypeErr {
}

#[derive(Error, Debug)]
pub enum UserErr {
    #[error("No RID found for key {0}")]
    NoRID(String),
    #[error("Value input is invalid")]
    BadVal,
    #[error("SQL query is malformed")]
    BadQuery(#[from] QueryErr),
    #[error("Put call was unsuccessful")]
    BadPut,
    #[error("No table found")]
    NoTable,
    #[error("Key {0} is too long for B+ tree")]
    LongKey(String),
    #[error("Error defining new table")]
    TableDefErr(#[from] TableDefErr),
    #[error("Table already exists")]
    TableExists,
    #[error("Table {0} not in scope")]
    TableNotInScope(String),
    #[error("Column {} not found in table {}", column, table)]
    ColumnNotFound {
        column: String,
        table: String,
    },
    #[error("Operation {:?} cannot be performed on type {:?}", op, ty)]
    BadOperand {
        op: Op,
        ty: Type,
    },
    #[error("Type of expression {:?} does not match expression {:?}", left, right)]
    TypeMismatch {
        left: Type,
        right: Type,
    },
    #[error("Cannot coerce null values")]
    NullTypeCoercion,
    #[error("Filtering expression cannot be evaluated as a boolean")]
    NonBoolFilter,
    #[error("Unequal number of target columns and values")]
    ColValMismatch,
    #[error("Column value cannot be null")]
    NotNullCol,
    #[error("Column name {0} is targeted/used multiple times")]
    DuplicateCol(String),
    #[error("Column {0} is missing a value; it cannot be Null")]
    MissingCol(String),
    #[error("Value expression is not a constant")]
    NonConstVal,
    #[error("Math done screwed up cause computers, and I'm too lazy to write a detailed error")]
    Math,
    #[error("Dropping catalog tables is not allowed")]
    CatalogTableDrop,
    #[error("A duplicate key already exists in the database")]
    DuplicateKey,
}

pub type UserResult<T> = std::result::Result<T, UserErr>;

#[derive(Error, Debug)]
pub enum TableDefErr {
    #[error("Non-keyable type marked as table key")]
    NonKeyableType,
    #[error("A key text attribute is not the last key amongst keyable types in the defined schema")]
    NonEndingTextKey,
    #[error("The defined schema has no key columns")]
    NoKey,
    #[error("The defined table name {0} already exists")]
    TableExists(String),
}

#[derive(Error, Debug)]
pub enum QueryErr {
    #[error("Non-Ascii byte found at position {}: {}", pos, byte)]
    NonAsciiChar {
        pos: usize,
        byte: u8,
    },
    #[error("String literal has no close")]
    StrLiteralNoClose,
    #[error("Non-utf-8 char found in query")]
    NonUtf8(#[from] std::str::Utf8Error),
    #[error("Int literal contains non-ascii digits")]
    BadIntParse(#[from] std::num::ParseIntError),
    #[error("Int literal contains non-ascii digits")]
    BadFloatParse(#[from] std::num::ParseFloatError),
    #[error("Unexpected token {} found when parsing query, expected {}", found, expected)]
    UnexpectedToken {
        found: Token,
        expected: String,
    },
    #[error("Input format {0} not recognized")]
    UnknownFormat(String),
    #[error("Unknown type {0}, valid types are: bool, int, uint, float, text, and blob")]
    UnknownType(String),
    #[error("The bare ! operator is not supported")]
    BareNull,
}

pub type QueryResult<T> = std::result::Result<T, QueryErr>;

impl From<DbErr> for io::Error {
    fn from(err: DbErr) -> Self {
        io::Error::new(io::ErrorKind::Other, err)
    }
}

pub trait Err {
    fn gen_error_response(&self) -> Response;
}

impl Err for DbErr {
    fn gen_error_response(&self) -> Response {
        match self {
            DbErr::TcpErr(err) => err.gen_error_response(),
            DbErr::UserErr(err) => err.gen_error_response(),
            DbErr::StoreErr(err) => err.gen_error_response(),
        }
    }
}

impl Err for TcpErr {
    fn gen_error_response(&self) -> Response {
        Response::ErrorResponse { 
            severity: "ERROR".into(),
            code: "XX000".into(),
            msg: self.to_string()
        }
    }
}

impl Err for UserErr {
    fn gen_error_response(&self) -> Response {
        Response::ErrorResponse { 
            severity: "ERROR".into(),
            code: "XX000".into(),
            msg: self.to_string()
        }
    }
}

impl Err for StoreErr {
    fn gen_error_response(&self) -> Response {
        Response::ErrorResponse { 
            severity: "ERROR".into(),
            code: "XX000".into(),
            msg: self.to_string()
        }
    }
}
