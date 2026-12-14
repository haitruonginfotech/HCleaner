//! The safety engine. Every removal decision goes through this crate.
//!
//! Principles: scanning is read-only; the frontend never supplies paths; every item is
//! re-validated immediately before it is touched; anything doubtful is rejected, never
//! "fixed up".

pub mod measure;
pub mod pathutil;
pub mod policy;
pub mod reject;
pub mod validate;

pub use measure::{
    Blocker, Guard, Measure, fingerprint_from_measure, fingerprint_of, measure_tree,
};
pub use pathutil::{PathCmp, canonical, lexical_absolute};
pub use policy::{ExclusionSet, SafetyPolicy};
pub use reject::RejectReason;
pub use validate::validate_item;
