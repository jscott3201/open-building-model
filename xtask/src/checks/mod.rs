//! The tree checks of the gate: rules from `AGENTS.md` that no cargo tool
//! enforces.
//!
//! Each check takes a [`crate::tree::Tree`] and returns what it found wrong.
//! Each has unit tests over fixture trees: a tree that breaks the rule must
//! fail, with the reason asserted, and a clean one must pass.

pub mod cargo_config;
pub mod file_size;
pub mod lint_allows;
pub mod lints;
pub mod tool_config;
