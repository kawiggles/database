use std::{
    path::Path,
    fs::{read_to_string},
    io::{Write, stdout, stdin},
    sync::RwLock,
};
use log::{info, warn};

use crate::{
    store::Store,
    query::Query,
};

pub fn run_cli(db: &RwLock<Store>) -> bool {
    print!("> ");
    stdout().flush().unwrap();
    let mut input = String::new();
    stdin().read_line(&mut input).unwrap(); // Maybe handle this? but shouldn't happen
    info!("CLI input received");

    let cli = parse_cli(&input);
    if let Cli::Stop = cli {
        return false;
    }

    exec_cli(cli, db);

    true
}

enum Cli {
    PrintTree,
    ValidateTree,
    FlushPager,
    Query(Query),
    Stop,
    Help,
    Unknown
}

fn parse_cli(input: &str) -> Cli {
    let args: Vec<&str> = input.trim().split_whitespace().collect();

    if args.len() < 1 {
        return Cli::Unknown;
    }

    match args[0] {
        "print" => {
            if args.len() < 2 {
                warn!(" - Cli command missing argument");
                println!("Cli command missing argument");
                return Cli::Unknown;
            }

            match args[1] {
                "tree" => {
                    info!(" - Cli command parsed as 'print tree'...");
                    Cli::PrintTree
                },
                _ => {
                    warn!(" - Cli command not recognized");
                    println!("Cli command not recognized");
                    Cli::Unknown
                }
            }
        },
        "validate" => {
            info!(" - Cli comand parsed as 'validate'...");
            Cli::ValidateTree
        },
        "flush" => {
            info!(" - Cli command parsed as 'flush'...");
            Cli::FlushPager
        },
        "stop" => {
            warn!(" - Command to stop server received...");
            Cli::Stop
        },
        "help" => {
            info!(" - Cli command parsed as 'help'");
            Cli::Help
        },
        _ => {
            info!("Executing query {}", input.trim());
            Cli::Query(Query(input.trim().into()))
        }
    }
}

fn exec_cli(cli: Cli, db: &RwLock<Store>) {
    info!(" - Executing command\n");
    match cli {
        Cli::PrintTree => todo!(),
        Cli::ValidateTree => {
            todo!()
        },
        Cli::FlushPager => db.write().unwrap().pager.flush().unwrap(),
        Cli::Stop => return,
        Cli::Help => {
            let help = read_to_string(Path::new("./help.txt")).unwrap();
            println!("{}", help);
        },
        Cli::Query(query) => match query.execute(db) {
            Ok(result) => println!("{result}"),
            Err(e) => println!("Error: {e:?}"),
        },
        Cli::Unknown => return,
    }
}
