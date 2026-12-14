//! A speed test of your own internet connection, started from the sidebar.
//!
//! It asks Cloudflare's public speed servers for data and sends some back, then reports how long a
//! round trip takes (ping), how fast data arrives (download) and how fast it leaves (upload). Those
//! servers see your internet address, as any website does; nothing else about you is sent. It runs
//! only when you press Start, and stops by itself after about twenty seconds.

use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;
use tao::event_loop::EventLoopProxy;

use crate::Ev;

const SERVER: &str = "https://speed.cloudflare.com/";
const DOWN_FOR: Duration = Duration::from_secs(8);
const UP_FOR: Duration = Duration::from_secs(6);
const STREAMS: usize = 4;

static RUNNING: AtomicBool = AtomicBool::new(false);

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new().timeout(Duration::from_secs(20)).user_agent("Thoren-Speed-Test").build()
}

/// Megabits per second for `bytes` in `secs`.
pub fn mbps(bytes: u64, secs: f64) -> f64 {
    if secs <= 0.0 {
        return 0.0;
    }
    bytes as f64 * 8.0 / 1_000_000.0 / secs
}

/// The middle of the round trips, which one slow answer cannot spoil.
pub fn middle(times: &mut [f64]) -> f64 {
    if times.is_empty() {
        return 0.0;
    }
    times.sort_by(|a, b| a.total_cmp(b));
    times[times.len() / 2]
}

/// Starts a test. False if one is running already.
pub fn start(proxy: EventLoopProxy<Ev>) -> bool {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return false;
    }
    std::thread::spawn(move || {
        let say = |v: serde_json::Value| {
            let _ = proxy.send_event(Ev::Speed(v.to_string()));
        };
        match run(&say) {
            Ok(()) => {}
            Err(why) => say(json!({"phase": "error", "msg": why})),
        }
        RUNNING.store(false, Ordering::SeqCst);
    });
    true
}

fn run(say: &dyn Fn(serde_json::Value)) -> Result<(), String> {
    let web = agent();
    say(json!({"phase": "ping"}));
    let mut times = Vec::new();
    for _ in 0..6 {
        let started = Instant::now();
        let mut body = web.get(&format!("{SERVER}__down?bytes=0")).call().map_err(|_| "Could not reach the speed test server. Check your connection.".to_string())?.into_reader();
        let mut sink = Vec::new();
        let _ = body.read_to_end(&mut sink);
        times.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    // The first answer pays for opening the connection.
    times.remove(0);
    let ping = middle(&mut times);
    say(json!({"phase": "down", "ping": ping.round()}));

    let down = transfer(true, DOWN_FOR, &|live| say(json!({"phase": "down", "ping": ping.round(), "live": live})))?;
    say(json!({"phase": "up", "ping": ping.round(), "down": down}));
    let up = transfer(false, UP_FOR, &|live| say(json!({"phase": "up", "ping": ping.round(), "down": down, "live": live})))?;
    say(json!({"phase": "done", "ping": ping.round(), "down": down, "up": up}));
    Ok(())
}

/// Moves data both ways on several connections for `how_long`; the speed over the time after the
/// first second, when the connections have picked up speed.
fn transfer(download: bool, how_long: Duration, live: &dyn Fn(f64)) -> Result<f64, String> {
    let moved = Arc::new(AtomicU64::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let failed = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let mut workers = Vec::new();
    for _ in 0..STREAMS {
        let (moved, stop, failed) = (moved.clone(), stop.clone(), failed.clone());
        workers.push(std::thread::spawn(move || {
            let web = agent();
            let block = vec![0u8; 1_000_000];
            let mut buffer = vec![0u8; 64 * 1024];
            while !stop.load(Ordering::Relaxed) {
                if download {
                    let Ok(response) = web.get(&format!("{SERVER}__down?bytes=10000000")).call() else {
                        failed.store(true, Ordering::Relaxed);
                        return;
                    };
                    let mut body = response.into_reader();
                    while !stop.load(Ordering::Relaxed) {
                        match body.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                moved.fetch_add(n as u64, Ordering::Relaxed);
                            }
                        }
                    }
                } else if web.post(&format!("{SERVER}__up")).send_bytes(&block).is_ok() {
                    moved.fetch_add(block.len() as u64, Ordering::Relaxed);
                } else {
                    failed.store(true, Ordering::Relaxed);
                    return;
                }
            }
        }));
    }
    // Measured from one second in, when the connections have picked up speed.
    let mut mark: Option<(Instant, u64)> = None;
    while started.elapsed() < how_long && !failed.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
        let now = moved.load(Ordering::Relaxed);
        if mark.is_none() && started.elapsed() >= Duration::from_secs(1) {
            mark = Some((Instant::now(), now));
        }
        if let Some((at, bytes)) = mark {
            live(mbps(now.saturating_sub(bytes), at.elapsed().as_secs_f64()));
        }
    }
    stop.store(true, Ordering::Relaxed);
    let (end, total) = (Instant::now(), moved.load(Ordering::Relaxed));
    for w in workers {
        let _ = w.join();
    }
    let Some((at, bytes)) = mark else { return Err("The test could not finish. Check your connection.".into()) };
    if failed.load(Ordering::Relaxed) && total <= bytes {
        return Err("The test could not finish. Check your connection.".into());
    }
    Ok((mbps(total.saturating_sub(bytes), end.duration_since(at).as_secs_f64()) * 10.0).round() / 10.0)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_are_in_megabits() {
        // 12.5 million bytes in one second is 100 megabits a second.
        assert!((mbps(12_500_000, 1.0) - 100.0).abs() < 1e-9);
        assert_eq!(mbps(5, 0.0), 0.0);
    }

    #[test]
    fn one_slow_answer_does_not_spoil_the_ping() {
        assert_eq!(middle(&mut [20.0, 22.0, 900.0, 21.0, 23.0]), 22.0);
        assert_eq!(middle(&mut []), 0.0);
    }
}
