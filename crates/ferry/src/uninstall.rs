//! Taking ferry off a server again. It has changed nothing of virtax's, so its own files are all there is to remove.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};

use crate::{fronting, links, moving, page, visiting};

/// What to remove.
#[derive(clap::Args)]
pub struct Uninstall {
    /// Leaves the keys of the links that were made here, so that a ferry installed later goes on with the same links
    #[arg(long)]
    keep_links: bool,
}

pub fn uninstall(args: Uninstall) -> Result<()> {
    if let Some(name) = moving::under_way()? {
        bail!("{name} moves, or has moved from here or to here and its connections still go over this server: see `ferry moves`");
    }
    if let Some(name) = visiting::under_way()? {
        bail!("{name} is on a visit: see `ferry visits`");
    }
    if let Some(what) = fronting::under_way()? {
        bail!("{what}: see `ferry fronts`");
    }
    let ferry = std::env::current_exe().context("ferry does not find itself")?;
    let mut files: Vec<PathBuf> = page::parts().into_iter().collect();
    files.push(ferry_dock::FILTER.into());
    files.push(ferry_dock::LOCK.into());
    if !args.keep_links {
        files.extend(links::file().parent().map(Path::to_owned));
    }
    // Itself last: what fails before can be tried again.
    files.push(ferry);
    for file in files {
        let removed = if file.is_dir() { std::fs::remove_dir_all(&file) } else { std::fs::remove_file(&file) };
        match removed {
            Ok(()) => println!("removed {}", file.display()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error).with_context(|| format!("cannot remove {}", file.display())),
        }
    }
    eprintln!("Machines that landed here stay, and so do the folders and registries machines were pushed to.");
    Ok(())
}
