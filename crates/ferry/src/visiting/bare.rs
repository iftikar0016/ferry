//! A visit without virtax, to try the page and the line: the machine comes from a folder with `state`, `memory`, `assets` and
//! `disk0`, and goes home into another.

use std::io::{Seek as _, SeekFrom};
use std::os::unix::fs::FileExt as _;

use super::shadow::{PAGE, Shadow};
use super::tab::{Heard, Tab, locked, next};
use super::*;

#[test]
#[ignore = "needs a folder with a machine, and a browser"]
fn a_visit_without_virtax() {
    let var = |name: &str| std::env::var(name).unwrap();
    let from = PathBuf::from(var("VISIT_FROM"));
    let stays: f64 = var("VISIT_STAYS").parse().unwrap();
    let (lines, came) = std::sync::mpsc::sync_channel(web::WAITING);
    let hub = std::sync::Arc::new(web::Hub { page: var("VISIT_PAGE").into(), lines, pieces: std::sync::Mutex::new(None) });
    web::serve(std::net::TcpListener::bind("0.0.0.0:7602").unwrap(), std::sync::Arc::clone(&hub));
    let key = Key::new([5; 32]);
    println!("http://127.0.0.1:7602/#{}", key.written());
    let (tab, socket, hears) = loop {
        match Tab::meets(came.recv().unwrap(), &key) {
            Ok(met) => break met,
            Err(error) => println!("{error:#}"),
        }
    };
    let (memory, disk) = (std::fs::File::open(from.join("memory")).unwrap(), std::fs::File::open(from.join("disk0")).unwrap());
    let (size, disk_size) = (memory.metadata().unwrap().len(), disk.metadata().unwrap().len());
    let away = tempfile::tempdir().unwrap();
    let shadow = std::sync::Arc::new(Shadow::at(&away.path().join("slow"), &away.path().join("fast"), size, &[disk_size]).unwrap());
    let mut at = 0;
    let mut holds = vec![0; 1 << 20];
    while let Ok(data) = (&disk).seek(SeekFrom::Start(at)).and_then(|_| {
        // SAFETY: a plain system call on this file.
        let data = unsafe { libc::lseek(std::os::fd::AsRawFd::as_raw_fd(&disk), at as i64, libc::SEEK_DATA) };
        if data < 0 { Err(std::io::Error::last_os_error()) } else { Ok(data as u64) }
    }) {
        let some = (disk_size - data).min(1 << 20) as usize;
        disk.read_exact_at(&mut holds[..some], data).unwrap();
        shadow.write(0, data, &holds[..some]).unwrap();
        at = data + some as u64;
    }
    let assets = std::fs::File::open(from.join("assets")).unwrap();
    let (assets_size, sealing, pieces) = (assets.metadata().unwrap().len(), tab.key().clone(), std::sync::Arc::clone(&shadow));
    *hub.pieces.lock().unwrap() = Some(("one".to_owned(), std::sync::Arc::new(move |part, at| {
        let holds = if part == 1 {
            let from = u64::from(at) * 65536;
            let mut holds = vec![0; (assets_size - from).min(65536) as usize];
            assets.read_exact_at(&mut holds, from)?;
            holds
        } else {
            pieces.piece(part as usize - 2, at.into())?
        };
        Ok(ferry_bill::channel::seal_piece(&sealing, u64::from(part) << 32 | u64::from(at), &holds))
    })));
    let card = std::sync::Arc::new(card::Card::open("bare0").unwrap());
    let heard = tab.listens(socket, hears, std::sync::Arc::clone(&shadow), card);
    tab.words(b'b', &serde_json::json!({ "name": "bare", "memory": size, "assets": assets_size, "disks": [{ "name": "boot", "size": disk_size }], "session": "one" }));
    let began = std::time::Instant::now();
    for at in (0..size).step_by(1 << 20) {
        memory.read_exact_at(&mut holds, at).unwrap();
        shadow.lay_memory(at, &holds).unwrap();
        let pages: Vec<(u32, Option<&[u8]>)> = holds.chunks(PAGE).enumerate().map(|(page, holds)| ((at / PAGE as u64) as u32 + page as u32, Some(holds))).filter(|(_, holds)| holds.unwrap().iter().any(|byte| *byte != 0)).collect();
        if !pages.is_empty() {
            tab.memory(&pages).unwrap();
        }
    }
    tab.laid_but(0).unwrap();
    println!("its memory went over in {:.2} s", began.elapsed().as_secs_f64());
    let state = std::fs::read(from.join("state")).unwrap();
    shadow.lay_state(&state).unwrap();
    let since = std::time::Instant::now();
    tab.opens();
    tab.say(b's', &[&0f64.to_le_bytes(), &state]);
    assert_eq!(next(&heard, Duration::from_secs(20)).unwrap(), Heard::Runs);
    println!("it ran there {:.3} s later", since.elapsed().as_secs_f64());
    let mut calls = false;
    let since = std::time::Instant::now();
    loop {
        match next(&heard, Duration::from_millis(20)) {
            Ok(Heard::Last(off)) => break println!("the last round came, {off:?}, {:.3} s", since.elapsed().as_secs_f64()),
            Ok(Heard::Gone(why)) => break println!("gone: {why}"),
            Ok(Heard::Home) => { calls = true; tab.say(b'h', &[]); }
            _ => {}
        }
        if since.elapsed().as_secs_f64() > stays && !calls {
            calls = true;
            tab.say(b'h', &[]);
        }
    }
    let rounds = locked(&tab.rounds);
    println!("{} rounds, {}, the largest {}", rounds.number, say::size(rounds.told), say::size(rounds.largest));
    drop(rounds);
    tab.leaves(&serde_json::json!({ "why": "it went home", "home": true, "held": 0.5 }));
    let to = PathBuf::from(var("VISIT_TO"));
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(to.join("state"), shadow.state().unwrap()).unwrap();
    std::fs::copy(away.path().join("fast/memory"), to.join("memory")).unwrap();
    let mut wrote = 0;
    let home = std::fs::File::options().write(true).open(from.join("disk0")).unwrap();
    shadow.away(0, |at, holds| { wrote += holds.len(); Ok(home.write_all_at(holds, at)?) }).unwrap();
    println!("{} of its disk changed", say::size(wrote as u64));
}
