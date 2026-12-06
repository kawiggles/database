use crate::{
    errors::{DbResult, UserErr},
    store::{
        bptree::BpTree,
        pager::{Page, DataPage, PageId, Pager,
            data::MAX_FREE_SPACE, page::SLOT_POINTER_SIZE},
        value::Value,
    },
};

use super::{
    Row, Rid,
    schema::{Schema},
};

#[derive(Debug, PartialEq)]
pub struct Table {
    pub tid: usize,
    pub name: String,
    pub tree_root: PageId,
    pub active_data: PageId,
    pub schema: Schema,
}

impl Table {

    /// Generates a new table from a predefined table id, name, and schema
    pub fn new(tid: usize, name: &str, schema: Schema, pager: &mut Pager) -> DbResult<Self> {
        let tree = BpTree::create(pager)?;
        let active_data = pager.alloc();
        let data = DataPage::new(active_data);
        pager.write(data)?;

        Ok(Self { tid, name: name.into(), tree_root: tree.root, active_data, schema })
    }

    /// Generates a table from a stored catalog row, used when opening catalog
    pub fn from_row(row: &Row, schema: Schema) -> DbResult<Self> {
        Ok(Self {
            tid: row.field(0)?,
            name: row.field(1)?,
            tree_root: row.field(2)?,
            active_data: row.field(3)?,
            schema
        })
    }

    /// Inserts a Row into a datapage, and then inserts the associated Rid into the Table b+ tree
    /// Errors if row's key already exists (use replace() instead)
    /// Use insert_row() in catalog.rs if a catalog is present (it should be)
    pub fn insert(&mut self, row: &Row, pager: &mut Pager) -> DbResult<()> {
        let mut tree = BpTree::open(self.tree_root);
        let key = self.schema.gen_key(&row)?;
        if tree.contains(&key, pager)? { return Err(UserErr::DuplicateKey)? }

        let bytes = self.schema.encode(&row)?;

        let rid = self.write_bytes(&bytes, pager)?;

        let old = tree.insert(&key, rid, pager)?;
        debug_assert!(old.is_none());

        Ok(())
    }

    /// Replaces a Row into a datapage, and then update the associated Rid if it was changed
    /// Errors if row's key isn't found
    /// Use replace_row() in catalog.rs if a catalog is present (it should be)
    pub fn replace(&mut self, row: &Row, pager: &mut Pager) -> DbResult<()> {
        let key = self.schema.gen_key(&row)?;
        let bytes = self.schema.encode(&row)?;

        let tree = BpTree::open(self.tree_root);
        let old = tree.get(&key, pager)?;
        
        let mut page = pager.read::<DataPage>(old.page)?;
        if page.overflow().is_none() && page.can_replace(bytes.len(), old.slot)? {
            page.replace(&bytes, old.slot)?;
            return pager.write(page).map_err(Into::into);
        }

        let rid = self.write_bytes(&bytes, pager)?;
        BpTree::open(self.tree_root).insert(&key, rid, pager)?;
        self.free_rid(&old, pager)
    }

    fn write_bytes(&mut self, bytes: &[u8], pager: &mut Pager) -> DbResult<Rid> {
        let rid = if bytes.len() > MAX_FREE_SPACE {
            let mut stub = DataPage::new(pager.alloc());

            let rid = stub.insert_overflow(&bytes, pager)?;
            pager.write(stub)?;

            rid
        } else {
            let mut data = pager.read::<DataPage>(self.active_data)?;
            if let Some(space) = data.free_space()
                && space as usize >= bytes.len() + SLOT_POINTER_SIZE {

                let rid = data.insert(&bytes)?;
                pager.write(data)?;
                rid
            } else {
                let mut new = DataPage::new(pager.alloc());
                self.active_data = new.header().id;

                let rid = new.insert(&bytes)?;
                pager.write(new)?;
                rid
            }
        };

        Ok(rid)
    }

    /// Clears a row from the table's BpTree and tombstones the slot in its associated datapage
    /// Use remove_row() in catalog.rs if a catalog is present (it should be)
    pub fn remove(&mut self, key: &str, pager: &mut Pager) -> DbResult<()> {
        let mut tree = BpTree::open(self.tree_root);
        let rid = tree.remove(key, pager)?;
        self.free_rid(&rid, pager)?;

        Ok(())
    }

    fn free_rid(&mut self, rid: &Rid, pager: &mut Pager) -> DbResult<()> {
        let mut old_data = pager.read::<DataPage>(rid.page)?;
        if old_data.overflow().is_some() { // if it does, get them from the delete calls
            old_data.delete_overflow(pager)?;
            pager.free(rid.page)?;
        } else {
            old_data.delete(rid.slot)?;
            if old_data.is_empty() && rid.page != self.active_data {
                pager.free(rid.page)?;
            } else {
                pager.write(old_data)?;
            }
        }

        Ok(())
    }

    /// Returns every Row in a table
    pub fn scan(&self, pager: &mut Pager) -> DbResult<Vec<Row>>{
        BpTree::open(self.tree_root)
            .scan_rids(pager)?
            .into_iter()
            .map(|rid| self.get_row(&rid, pager))
            .collect()
    }

    /// Returns a single Row from a table, identified by Rid
    pub fn get_row(&self, rid: &Rid, pager: &mut Pager) -> DbResult<Row> {
        let page = pager.read::<DataPage>(rid.page)?;
        let bytes = page.get(rid.slot, pager)?;

        Ok(self.schema.decode(&bytes)?)
    }
}

impl From<&Table> for Row {
    fn from(table: &Table) -> Self {
        Self(vec![
            Some(Value::Uint(table.tid)),
            Some(Value::Text(table.name.clone())),
            Some(Value::Uint(table.tree_root.get())),
            Some(Value::Uint(table.active_data.get())),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Catalog;
    use tempfile::NamedTempFile;

    fn _setup() -> (Catalog, Pager) {
        let file = NamedTempFile::new().unwrap();
        let mut pager = Pager::new(file.path().to_str().unwrap()).unwrap();
        let catalog = Catalog::init(&mut pager).unwrap();

        (catalog, pager)
    }
}
