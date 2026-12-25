# kawika-db
**kawika-db** is a networked and serialized SQL database written in Rust. My aim in building this project was to learn how Rust and databases work, to build skills in networking and multithreading, and to attempt a serious project instead of a toy project. Despite this last ambition, this project is still essentially and extremely complex toy version of projects which already exist. **THIS IS A LEARNING PROJECT ONLY! DO NOT USE THIS AS AN ACTUAL DATABASE!**

## How to Run It
In order to run this project, you need to have Rust installed.

Firstly, clone the git repository with `git clone https://github.com/kawiggles/database.git`, and then `cd` into it.

Run `cargo build --release` in order to build the executable, which can be run inside the directory as with `./target/release/database`. Running this executable will create a log file and database file in the directory that you run it. You can also simply run it with `cargo run`.

The database is unpopulated by default, but you can use `/scripts/gen_table.sh` to populate a running database. This script uses psql, so make sure you have postgresql installed if you want to use it. It is heavily advised that you use psql anyways, since the basic cli interface I wrote is extremely ugly because I threw it together in about 15 min. 

### SQL Operations
The database currently allows for a small set of SQL operations:
- CREATE
- DROP
- SELECT
- INSERT
- UPDATE
- DELETE

Statements cannot currently be nested. Objects in the database are limited to tables and their columns for simplicity's sake.

## Architecture and Design
This is a fairly typical database, essentially copying directly from PostgreSQL in the sense that it uses a b+ tree and fixed page sizes. I did this because it was easier than learning a complex architecture on top of a new programming language and a bunch of new programming concepts. A core decision/restriction was to reduce the number of external dependencies so that I could learn what those dependencies were abstracting away. The nonstandard crates I use right now are:
+ log/simplelog
+ tempfile
+ thiserror
+ ctrlc
+ fastrand
+ tokio

ctrlc, tokio, thiserror, and log/simplelog are likely to be permanent inclusions. fastrand and tempfile are included for the purposes of testing, allowing me to build temporary database files and do random I/O on the database for stress testing.

### Storage
The core of the database engine is the pager, which is the abstract layer that exist on top of raw storage. This is the operational unit that handles actual interactions with storage. The pager architecture was a lot of fun to write because it deals with fixed binary buffers and designing schemas for serializing and deserializing structures in memory.

The database is contained in one file: `kawika.db`. This file is organized into 4KB (4096 byte) pages. Pages are referenced by their PageId, which is a u64 value corresponding with the page's offset, in multiples of 4096 bytes, from the start of the database document. The first page of the database is reserved for the database header, which contains the database magic number, version number, configuration options, and the free page list head (more on this later). This makes a PageId of 0 invalid, which allows us to encode an optional PageId as 8 bytes instead of 9 with bincode_next (a PageId of 0 means None). This is useful because optional PageIds act as pointers to other pages in several page encoding schemas.

Speaking of pages, there are five types of pages: `BranchPages`, `LeafPages`, `DataPages`, `OverflowPages`, and `FreePages`. Each of these is a struct which implements a `Page` trait. This trait allows for each page to share an interface for serialization, deserialization, instantiation, and deletion, along with a few utility functions. Each page has a `PageHeader` which encodes the page's id, type, and available space. The header uses exactly 15 bytes. The rest of the page is organized with slotted page architecture, allowing multiple entries to exist per page (a major improvement over version 0.1.0!). Starting from the end of the page header, 4 byte slot pointers are appended to the front of the page's free space, while entries grow from the back. For instance, this is the layout of a `DataPage`.

+======+==+==+==+===================+========+==============+========+
|Header|s1|s2|s3|    empty space    |  data  |     data     |overflow|
+======+==+==+==+===================+========+==============+========+
0      15 19 23 27                                          4088     4096


The pager itself is essentially a struct that holds the database filepath, metadata, and a suite of methods to expose pages to the b+ tree for read write operations. Critically, the pager writes changes by adding all the modified pages to a hash map from their page indices, and then writes all the updated pages once the database operation is complete. The pager also keeps tracks of pages which have been deleted so that they can be reallocated, preventing the database from using unnecessary extra space.

The design flaw is that this is really slow, as only one mutation can occur at a time. The better option is to employ a buffer pool and use a guard system to expose read/write locked pages to the b+ tree and catalog

### Catalog

### SQL Parsing and Execution

### Networking
Networking is accomplished through the tokio `net`crate. The server uses tokio to start a thread for the local cli, and then creates a new thread for each connection that it receives. A RwLock allows multiple clients to interact with the database simultaneously. The server is abstracted as a struct with methods that wrap the initialization of the TCP socket and the local database as well as handle client connections.

The server has been set up to use the postgresql protocol, meaning that prebuilt tools like psql work with the server. However, I haven't implemented SQL yet, so you have to use my weird GET/SET/DEL syntax. That will come later. Also the protocol super isn't built out, so you can really only input and output values you enter manually. Work on this coming. 

## Project Details
### History of the Project
The project has slowly added features as I've learned about Rust. Here's a rough timeline of progress I've made on the project:
+ 6/3/26: project started
+ 6/5/26: basic key-value store with hash map implemented
+ 6/9/26: b+ tree implementation
+ 6/14/26: pager implemented
+ 6/19/26: basic networking implementation
+ 6/21/26: basic multithreading implementation 
+ 7/4/26: basic version of postgresql protocol
+ 7/26/26: tokio async implementation
+ 9/7/26: b+ tree and pager refactor, bincode dependency removed
+ 11/2/26: catalog, overflow and data pages, table methods
+ 12/1/26: lexer and ast refactor and ast binding
+ 12/6/26: volcano iterator executor

### Known Bugs
+ still panics immediately, not very useful
+ \q with psql does not work, as far as I can tell
+ a tokio thread failing messes up the local cli
+ a BUNCH of postgresql networking isn't being handled, specifically error messages and also cancelling

### Future Plans
Because this project is for learning, it will be under constant, slow development for pretty much the entirety of its existence. I aim to add features that will help me learn about programming and systems architecture. If I'm lucky, this project may one day end up as a functional database. Below is the running list of things I'm looking to accomplish.
+ Modify Pager
    + Add a buffer pool to reduce the number of I/O operations
    + Have the pager use guards and cursor to:
        + Reduce the number of deserialization calls necessary
        + Allow for multithreaded I/O operations
        + Avoid having the compiler being the entirety of concurrency control
+ Improve resiliency
    + Do an error handling overhaul
        + Update errors to contain more helpful information
        + Unify failure modes for categories of errors
    + Do a WAL (this will be hell)
    + Better logging throughout project
+ Add configuration file and parser with serde, configure page size, server port, and db file path
