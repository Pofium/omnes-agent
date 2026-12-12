pub mod builtin;
mod runner;
mod traits;

pub use runner::HookRunner;
// HookHandler, HookResult, HookAction and SessionStartReason are part of the
// crate's public hook API surface. They may appear unused internally but are
// intentionally re-exported for external integrations and future plugin authors.
#[allow(unused_imports)]
pub use traits::{HookAction, HookHandler, HookResult, SessionStartReason};
