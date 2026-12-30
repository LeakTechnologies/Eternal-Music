//! Windows adapters for behavior recovered from iTunes 11.

#[cfg(windows)]
mod cdrom;
#[cfg(windows)]
mod collation;
#[cfg(windows)]
pub mod file_drop;
mod locale;
pub use locale::user_country_code;

pub mod clipboard;
pub mod http;
mod recycle;
pub mod shell;
#[cfg(windows)]
mod single_instance;
#[cfg(windows)]
pub use cdrom::{cdrom_drives, CdromDevice};
#[cfg(windows)]
pub use collation::Itunes11TextComparator;
pub use recycle::{move_to_recycle_bin, RecycleError};
#[cfg(windows)]
pub use single_instance::{focus_existing_window, InstanceGuard, SingleInstance, APP_MUTEX};
