//! Graph-backed publication, one module per pipeline stage: Collect →
//! Reason → Document → Assemble → Resolve publication → Render, all on one
//! shared dataset. `core` is shared by every stage; collectors, documentors,
//! the planner and renderers import only `core` and never one another; `app`
//! orchestrates them.

pub mod app;
pub mod collectors;
pub mod core;
pub mod documentors;
pub mod planner;
pub mod renderers;
