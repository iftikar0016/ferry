//! Saving: the machine of a link as whole files, for looking into and for running in software.

use std::fs::File;
use std::os::unix::fs::FileExt as _;
use std::path::PathBuf;

use anyhow::{Context as _, Result};
use ferry_bill::{Link, PartKind};

use crate::land::bill;
use crate::say::{self, Progress};
use crate::unload::{Target, bring};

/// What to save, and where to.
#[derive(clap::Args)]
pub struct Save {
    /// The link
    link: Link,
    /// A folder, which is made when it is not there
    folder: PathBuf,
}

/// Writes `state`, `memory`, `assets` and `disk0`, `disk1`, … into the folder. What is zeros takes no room.
pub fn save(args: Save) -> Result<()> {
    let (store, bill) = bill(&args.link)?;
    std::fs::create_dir_all(&args.folder)?;
    let mut disks = 0;
    let mut files = Vec::new();
    for part in &bill.parts {
        let name = match part.kind {
            PartKind::State => "state".to_owned(),
            PartKind::Memory => "memory".to_owned(),
            PartKind::Assets => "assets".to_owned(),
            PartKind::Disk => {
                disks += 1;
                format!("disk{}", disks - 1)
            }
        };
        let path = args.folder.join(&name);
        let file = File::create(&path).with_context(|| format!("cannot make {}", path.display()))?;
        file.set_len(part.size)?;
        files.push(file);
    }
    let lay: Vec<Box<dyn Fn(u64, &[u8]) -> Result<()> + Sync>> = files
        .into_iter()
        .map(|file| Box::new(move |at, piece: &[u8]| Ok(file.write_all_at(piece, at)?)) as Box<_>)
        .collect();
    let targets: Vec<Target<'_>> =
        bill.parts.iter().zip(&lay).map(|(part, lay)| Target { part, lay }).collect();
    let of = targets.iter().flat_map(|target| &target.part.rows).map(|row| u64::from(row.place.len)).sum();
    let progress = Progress::new("fetched", of);
    let fetched = bring(&store, &args.link.key, &bill, &targets, &|more| progress.add(more))?;
    progress.end();
    eprintln!("{} is in {}; {} fetched", bill.head.machine.name, args.folder.display(), say::size(fetched));
    Ok(())
}
