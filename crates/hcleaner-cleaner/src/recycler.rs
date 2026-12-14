use std::path::Path;

/// Moves one filesystem entry to the platform's recycle facility.
///
/// Implementations must **never** delete permanently: on failure they return `Err` and
/// leave the entry untouched.
pub trait Recycler: Send + Sync {
    /// Can this entry be recycled at all (local fixed drive with a Recycle Bin)?
    fn available_for(&self, path: &Path) -> bool;
    fn recycle(&self, path: &Path) -> Result<(), String>;
}

/// The operating system's Recycle Bin / Trash.
///
/// On Windows the `trash` crate uses `ITransferSource::RecycleItem`, which only recycles and
/// reports an error for items that do not fit instead of deleting them permanently.
#[derive(Debug, Default, Clone, Copy)]
pub struct SystemRecycler;

impl Recycler for SystemRecycler {
    fn available_for(&self, path: &Path) -> bool {
        hcleaner_platform::fsmeta::is_fixed_local_drive(path)
    }

    fn recycle(&self, path: &Path) -> Result<(), String> {
        trash::delete(path).map_err(|e| e.to_string())
    }
}
