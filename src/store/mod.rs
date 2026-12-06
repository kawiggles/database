pub mod value;
pub mod bptree;
pub mod pager;
pub mod catalog;
pub mod relation;

use std::{
    path::Path,
};

use crate::{
    errors::{DbResult},
    store::{
        pager::{Pager},
        value::Value,
        catalog::Catalog,
    }
};

// Buffer pool for database, holds cache?
// Not here numbnutz
pub struct Store {
    pub catalog: Catalog,
    pub pager: Pager,
}

// Next major work happens here, plan is volcano iterator, cause splosions
impl Store {
    pub fn start(filepath: &str) -> DbResult<Self> {
        let path = Path::new(filepath);

        if path.exists() {
            let mut pager = Pager::open(filepath)?;
            let catalog = Catalog::open(&mut pager)?;
            
            Ok(Self { catalog, pager })
        } else {
            let mut pager = Pager::new(filepath)?;
            let catalog = Catalog::init(&mut pager)?;

            Ok(Self { catalog, pager })
        }
    }

    pub fn rollback(&mut self) -> DbResult<()> {
        self.pager.discard()?;
        self.catalog = Catalog::open(&mut self.pager)?;
        Ok(())
    }

    pub fn exit(&mut self) -> DbResult<()> {
        self.pager.close()?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
}
