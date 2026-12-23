//! Core logic of Odoo Dev Specs, independent of the desktop shell:
//! chat events, AI provider adapters and the on-disk session workspace.

pub mod antigravity;
pub mod assistant;
pub mod attachments;
pub mod chat;
pub mod claude;
pub mod errors;
pub mod events;
mod fsutil;
pub mod guides;
pub mod locate;
pub mod models;
pub mod project_context;
pub mod project_databases;
pub mod providers;
pub mod runner;
pub mod search;
pub mod settings;
pub mod skills;
pub mod transcript;
pub mod turn;
pub mod usage;
pub mod workspace;
