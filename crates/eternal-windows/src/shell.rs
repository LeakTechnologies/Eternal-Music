//! Showing a file where it lives.
//!
//! The original's "Show in Windows Explorer" opens the containing folder with
//! the file selected. Explorer already does that from a command line, so this
//! asks it rather than driving the shell API: one process launch, no window
//! handles to own, and the same result the operator expects.

use std::path::Path;

use anyhow::{bail, Result};

/// Open the folder that contains `path`, with the file selected.
pub fn reveal(path: &Path) -> Result<()> {
    if !path.is_file() {
        bail!(
            "{} is not a file, so there is nothing to show",
            path.display()
        );
    }
    #[cfg(windows)]
    {
        // The comma is Explorer's argument: the switch and the path, not two
        // arguments. `Command` quotes the path for us.
        let argument = format!("/select,{}", path.display());
        std::process::Command::new("explorer")
            .arg(argument)
            .spawn()
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!("could not open Explorer: {error}"))
    }
    #[cfg(not(windows))]
    {
        bail!("showing a file in the file manager is a Windows facility")
    }
}

/// Open a folder in the file manager.
pub fn open_folder(path: &Path) -> Result<()> {
    if !path.is_dir() {
        bail!("{} is not a folder", path.display());
    }
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| anyhow::anyhow!("could not open Explorer: {error}"))
    }
    #[cfg(not(windows))]
    {
        bail!("opening a folder is a Windows facility")
    }
}
