pub mod document;
pub mod folder;
mod governance;
pub mod template;

pub use document::{CheckoutOutcome, DocumentService, LockOutcome, RestoreVersionResult};
pub use folder::FolderService;
pub use governance::{
    CopyOutcome, DecideOutcome, DocGovernanceService, MoveOutcome, PurgeOutcome, SortOutcome,
};
pub use template::TemplateService;
