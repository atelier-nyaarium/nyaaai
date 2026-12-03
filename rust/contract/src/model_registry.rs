//! The model registry port.

use crate::cancel::{CancelToken, Unsubscribe};
use crate::future::BoxFuture;
use crate::shapes::model::{ModelRow, StoredRegistry, TestRecord};

/// How a record's write ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    Written,
    /// Why not.
    Refused(String),
    /// Cancelled before its turn to write.
    Cancelled,
}

/// Rows and the stored registry.
pub trait ModelRegistry: Send + Sync {
    fn rows(&self) -> Vec<ModelRow>;

    /// Records, added keys and hidden keys.
    fn stored(&self) -> StoredRegistry;

    /// Writes one record.
    fn record(
        &self,
        entry: &str,
        id: &str,
        record: TestRecord,
        cancel: &CancelToken,
    ) -> BoxFuture<'_, Recorded>;

    /// Told when rows or the stored registry changed; the result unsubscribes.
    fn on_change(&self, listener: Box<dyn Fn() + Send + Sync>) -> Unsubscribe;
}
