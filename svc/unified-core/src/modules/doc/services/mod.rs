pub mod document;
pub mod folder;
mod governance;
pub mod template;

pub use document::{CheckoutOutcome, DocumentService, LockOutcome, RestoreVersionResult};
pub use folder::FolderService;
pub use governance::{
    ApprovalFilter, CopyOutcome, DecideOutcome, DocGovernanceService, MoveOutcome, PurgeOutcome,
    SortOutcome, WriteOutcome,
};
pub use template::TemplateService;
