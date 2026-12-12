//! Which bytes each file holds on the share server: the shared document's
//! `assets` map of a file's path to the hash of its bytes (ADR 0065). A
//! peer without the space folder finds a file's bytes by it, and a peer
//! with the folder writes the file from it.

use specular_doc::Command;
use yrs::{Any, Map, Out, ReadTxn, TransactionMut};

use super::{CanvasSync, Dirty, Run};

impl<S: Clone + Default> CanvasSync<S> {
    /// Makes `hash` the shared hash of `file`, or takes it away.
    pub(super) fn write_asset(&self, txn: &mut TransactionMut<'_>, file: &str, hash: Option<&str>) {
        match hash {
            Some(hash) => {
                if read(txn, &self.assets, file).as_deref() != Some(hash) {
                    self.assets.insert(txn, file, hash);
                }
            }
            None => {
                if self.assets.get(txn, file).is_some() {
                    self.assets.remove(txn, file);
                }
            }
        }
    }

    /// Gives the document the hashes a transaction changed.
    pub(super) fn project_assets<T: ReadTxn>(&self, txn: &T, dirty: &Dirty, run: &mut Run<'_>) {
        for file in &dirty.assets {
            let wanted = read(txn, &self.assets, file);
            if run.document.asset(file) != wanted.as_deref() {
                run.run(Command::SetAsset {
                    file: file.clone(),
                    hash: wanted,
                });
            }
        }
    }
}

/// The hash `map` holds for `file`, when it holds a string.
fn read<T: ReadTxn>(txn: &T, map: &yrs::MapRef, file: &str) -> Option<String> {
    match map.get(txn, file) {
        Some(Out::Any(Any::String(hash))) => Some(hash.to_string()),
        _ => None,
    }
}
