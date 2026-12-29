//! Writing files so that there's always a whole one, the way Stash does it.

use std::{fs, io, io::Write, path::Path, time::Duration};

const CHANGED: &str = "Couldn’t save: the disk didn’t keep what was written.";

/// Virus scanners hold on to a file for a moment, and Windows then refuses to touch it.
pub fn patiently<T>(mut action: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    for wait in [10, 30, 60, 120, 250, 500] {
        match action() {
            // 5 is access denied, 32 and 33 mean another program has it open.
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32 | 33)) => std::thread::sleep(Duration::from_millis(wait)),
            done => return done,
        }
    }
    action()
}

/// All of a file. None if there isn't one. If it's there and can't be read right now that's an error: whoever takes it for none
/// saves over it.
pub fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match patiently(|| fs::read(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Deletes what's left of this file from before the last new version: the copy in `previous`, which is only good until that one has
/// started, and what a stopped PC may have left of putting it back.
pub fn drop_older(path: &Path) -> io::Result<()> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return Ok(()) };
    for old in [folder.join("previous").join(name), path.with_extension("back")] {
        match patiently(|| fs::remove_file(&old)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// Whether it's worth trying to read it. It never waits.
pub fn opens(path: &Path) -> bool {
    fs::File::open(path).map_or_else(|e| e.kind() == io::ErrorKind::NotFound, |_| true)
}

/// Waits until nobody has this file open. False if that takes too long.
pub fn is_let_go(path: &Path, most: Duration) -> bool {
    let mut how = fs::OpenOptions::new();
    how.read(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut how, 0);
    let since = std::time::Instant::now();
    loop {
        match how.open(path) {
            Ok(_) => return true,
            Err(e) if e.kind() == io::ErrorKind::NotFound || since.elapsed() >= most => return false,
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// A file that makes no sense any more is kept beside where the next one will be written.
pub fn set_aside(path: &Path) {
    let _ = fs::copy(path, path.with_extension("broken"));
}

/// Writes beside the target, flushes, checks, then swaps it in: a crash leaves the old file or the new one, never half of one.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let failed = |e: io::Error| format!("Couldn’t save: {e}");
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    let mut name = path.file_name().ok_or("Couldn’t save: that isn’t a file name.")?.to_owned();
    name.push(".tmp");
    let fresh = path.with_file_name(name);
    let written = patiently(|| fs::File::create(&fresh))
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .map_err(failed)
        .and_then(|()| match patiently(|| fs::read(&fresh)) {
            Ok(back) if back == bytes => Ok(()),
            Ok(_) => Err(CHANGED.to_owned()),
            Err(e) => Err(failed(e)),
        })
        .and_then(|()| patiently(|| fs::rename(&fresh, path)).map_err(failed));
    if written.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    written?;
    match patiently(|| fs::read(path)) {
        Ok(back) if back != bytes => Err(CHANGED.to_owned()),
        _ => Ok(()),
    }
}
