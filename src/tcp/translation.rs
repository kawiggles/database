use crate::VERSION;
use crate::tcp::{
    request::{Request, StartupMessage},
    response::{Response, ServerState, RowField, FieldFormat},
};
use crate::store::{
    Store,
};
use crate::errors::{DbResult};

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

// TODO: pass CommandComplete tag from parse to this function
pub fn translate(request: Request, db: &mut Arc<RwLock<Store>>) -> DbResult<Vec<Response>> {
    match request {
        Request::Query(query) => {
            let result = query.execute(db.as_ref())?;
            todo!()
        },
        Request::Termination => Ok(vec![Response::Terminate]),
    }
}
