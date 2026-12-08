//! The independently archived Python compiler used for end-product comparisons.
#[path = "git_reference.rs"]
mod git_reference;
pub use git_reference::Scratch;
use std::path::Path;
pub const REFERENCE: &str = "dfd4404c62a69fbb31668eb59855832d518548c9";
pub fn extract(root: &Path) -> std::result::Result<(), Box<dyn std::error::Error>> {
    git_reference::extract_from(
        root,
        REFERENCE,
        &[
            "bio2rtl",
            "semantic_frontend",
            "tools",
            "technology",
            "*.py",
        ],
    )
}
