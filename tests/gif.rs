//! What the GIF maker costs: how much memory, and how long it takes. Memory is counted for the whole program, so this has it for itself.

use snap::{film::Sink, gif::GifSink};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::{Duration, Instant},
};

struct Counted;

static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MOST.fetch_max(NOW.fetch_add(layout.size(), Relaxed) + layout.size(), Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        NOW.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static COUNTED: Counted = Counted;

fn noise(x: u32, y: u32) -> u32 {
    let mixed = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263)).wrapping_mul(1_274_126_177);
    mixed ^ mixed >> 15
}

/// Something like letters: dark dots with a grey edge, in lines and words.
fn letter(x: u32, y: u32) -> Option<u32> {
    let (line, down) = (y / 18, y % 18);
    let (column, across) = (x / 9, x % 9);
    let inked = |a: u32, b: u32| noise(column * 5 + a / 2, line * 7 + b / 3).is_multiple_of(2);
    if down >= 12 || across >= 7 || noise(column / 6, line).is_multiple_of(5) || !inked(across, down) {
        return None;
    }
    Some(if across > 0 && inked(across - 1, down) { 0x1E2228 } else { 0x868C94 })
}

/// A made-up screen: a gradient behind, a window with text that scrolls, and one with a picture that moves.
fn screen(wide: u32, high: u32, at: u32) -> Vec<u8> {
    let (left, top) = (40 + at * 7 % (wide / 2), 60 + at * 3 % (high / 3));
    let dot = |x: u32, y: u32| {
        if (left..left + 380).contains(&x) && (top..top + 260).contains(&y) {
            let (x, y) = (x - left, y - top);
            return if y < 28 { 0x2B2F36 } else { (90 + x / 4 + noise(x, y) % 9) << 16 | (60 + y / 2) << 8 | (200 - (x + y) / 5) };
        }
        if (wide / 3..wide - 60).contains(&x) && (90..high - 70).contains(&y) {
            return letter(x, y + at * 5).unwrap_or(0xFDFDFD);
        }
        (40 + 90 * y / high) << 16 | (44 + 30 * x / wide) << 8 | (110 - 40 * y / high)
    };
    (0..wide * high).flat_map(|i| dot(i % wide, i / wide).to_le_bytes()).collect()
}

fn place(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("snap-gif-{name}-{}.gif", std::process::id()))
}

#[test]
fn a_long_recording_takes_no_more_memory_than_a_short_one() {
    let (wide, high) = (640, 400);
    let frames: Vec<Vec<u8>> = (0..12).map(|i| screen(wide, high, i)).collect();
    let file = place("memory");
    let before = NOW.load(Relaxed);
    let most = [12, 240].map(|many| {
        MOST.store(before, Relaxed);
        let mut sink = Box::new(GifSink::new(&file, wide, high, 100).unwrap());
        // As fast as they'll go: it has to hold them back.
        for i in 0..many {
            sink.frame(&frames[i % frames.len()], Duration::from_millis(i as u64 * 40)).unwrap();
        }
        sink.finish(Duration::from_millis(many as u64 * 40)).unwrap();
        MOST.load(Relaxed) - before
    });
    let written = std::fs::metadata(&file).unwrap().len() as usize;
    std::fs::remove_file(&file).unwrap();
    let one = (wide * high * 4) as usize;
    println!("at most {} KB for {} KB a frame, and {} KB on the disk", most[1] >> 10, one >> 10, written >> 10);
    assert!(most.iter().all(|most| *most < 12 * one + (10 << 20)), "{most:?}");
    assert!(most[1] < most[0] + 2 * one, "{most:?} for a file of {written}");
}

#[test]
#[ignore = "only a guide: how long it takes depends on the PC"]
fn how_long_it_takes() {
    let (wide, high, many) = (1200, 800, 40);
    let frames: Vec<Vec<u8>> = (0..many).map(|i| screen(wide, high, i)).collect();
    for quality in [100, 80, 50, 20] {
        let file = place("time");
        let begun = Instant::now();
        let mut sink = Box::new(GifSink::new(&file, wide, high, quality).unwrap());
        for (i, frame) in frames.iter().enumerate() {
            sink.frame(frame, Duration::from_millis(i as u64 * 66)).unwrap();
        }
        sink.finish(Duration::from_millis(u64::from(many) * 66)).unwrap();
        let each = begun.elapsed().as_secs_f64() * 1000.0 / f64::from(many);
        println!("quality {quality:3}: {each:5.1} ms and {:4} KB a frame", std::fs::metadata(&file).unwrap().len() / 1024 / u64::from(many));
        if std::env::var_os("SNAP_GIF_KEEP").is_none() {
            std::fs::remove_file(&file).unwrap();
        }
    }
}
