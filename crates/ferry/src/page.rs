//! The page that opens a machine in a browser. Its files are installed beside ferry, and a folder that machines are
//! pushed into gets them too, so that any web server over the folder is enough.

use std::path::PathBuf;

use anyhow::{Context as _, Result};
use ferry_store::Store;

/// Where the parts of ferry that are no program to call are installed: `../lib/ferry` from where ferry itself is.
pub fn parts() -> Option<PathBuf> {
    let ferry = std::env::current_exe().ok()?;
    let parts = ferry.parent()?.join("../lib/ferry");
    parts.canonicalize().ok()
}

/// Lays the page into the place. A registry has no room for one, and a ferry without a page pushes all the same.
pub fn lay(store: &Store) -> Result<()> {
    let Some(files) = parts().and_then(|parts| std::fs::read_dir(parts.join("page")).ok()) else {
        return Ok(());
    };
    for file in files {
        let path = file?.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        // A visit's page is of use only to the server that has the machine.
        if name.starts_with("visit") {
            continue;
        }
        let bytes = std::fs::read(&path).with_context(|| format!("cannot read {}", path.display()))?;
        store.keep_page(name, &bytes)?;
    }
    Ok(())
}
