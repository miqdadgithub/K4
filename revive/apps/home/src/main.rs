use k4_platform::{Display, EinkFb, GrayFrame, InputReader, Rect, Refresh};
use std::time::{Duration, Instant};

fn selftest(secs: u64) -> std::io::Result<()> {
    let mut fb = EinkFb::open("/dev/fb0")?;
    let (w, h) = fb.size();
    println!("fb size {w}x{h}");
    let mut frame = GrayFrame::new(w, h, 255);
    for y in 300..500 {
        for x in 200..400 {
            frame.set(x, y, 0);
        }
    }
    fb.present(&frame, Rect { x: 0, y: 0, w: w as i32, h: h as i32 }, Refresh::Full)?;
    println!("drew black 200x200 square at (200,300)");
    let mut input = InputReader::open(&["/dev/input/event0", "/dev/input/event1"])?;
    println!("Back (158) held: {}", input.key_held(158)?);
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        for ev in input.poll(200)? {
            println!("{:?} {:?} t={}ms", ev.key, ev.action, ev.time_ms);
        }
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--selftest") {
        let secs = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(10);
        if let Err(e) = selftest(secs) {
            eprintln!("selftest failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    println!("revive v2 home {}", env!("CARGO_PKG_VERSION"));
}
