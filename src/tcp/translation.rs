use crate::VERSION;
use crate::{
    errors::DbResult,
    tcp::{
        request::{Request, StartupMessage},
        response::{Response, ServerState, RowField},
    },
    store::{Store, value::Value},
    query::QueryResult,
};

use std::{
    sync::{Arc, RwLock},
};
use log::{info};

pub fn translate_startup(message: StartupMessage, _db: &mut Arc<RwLock<Store>>) -> Vec<Response> {
    info!("Startup message version is {}", message.0);
    info!(" - Generating startup message response");
    // TODO: handle potential error instead of just saying "yeah we good"
    vec![
        Response::AuthenticationOk,
        Response::ParameterStatus { name: "server_version".into(), val: VERSION.to_string() },
        Response::ParameterStatus { name: "client_encoding".into(), val: "UTF8".into() },
        Response::ParameterStatus { name: "DateStyle".into(), val: "ISO, MDY".into() },
        Response::ParameterStatus { name: "integer_datetimes".into(), val: "on".into() },
        // TODO: get actual process id and generate a key
        Response::BackendKeyData { pid: 0, key: 0 },
        Response::ReadyForQuery(ServerState::Idle),
    ]
}

pub fn translate(request: Request, db: &mut Arc<RwLock<Store>>) -> DbResult<Vec<Response>> {
    match request {
        Request::Query(query) => {
            match query.execute(db.as_ref())? {
                QueryResult::Command { tag, count } => Ok(vec![
                    Response::CommandComplete(match count {
                        Some(n) => format!("{tag} {n}"),
                        None => tag.to_string(),
                    }),
                    Response::ReadyForQuery(ServerState::Idle),
                ]),
                QueryResult::Rows { names, types, rows } => {
                    let mut responses = vec![Response::RowDescription(names.into_iter()
                        .zip(types.into_iter())
                        .map(|(name, ty)| RowField::new(name, ty))
                        .collect())];

                    // yes, this is unnecessary showing off, but it's cool af
                    responses.extend(rows.iter().map(|row| Response::DataRow(
                        row.0.iter().map(|v| v.as_ref().map(Value::to_bytes)).collect()
                    )));

                    responses.push(Response::CommandComplete(format!("SELECT {}", rows.len())));
                    responses.push(Response::ReadyForQuery(ServerState::Idle));

                    Ok(responses)
                },
            }
        },
        Request::Termination => Ok(vec![Response::Terminate]),
    }
}
