//! Local Odoo for screenshots: setup (source + virtualenv), fresh databases and
//! servers run with `odoo-bin` directly, plus the first-run environment check.

pub mod doctor;
pub mod process;
pub mod runtime;
pub mod setup;
pub mod support;
pub mod system;
#[cfg(feature = "testing")]
pub mod testing;
pub mod version;
