//! CPU preparation for rendering. The simulation, window and command
//! submission stay on the game thread. Never change Rayon's global pool.
use rayon::{ThreadPool, ThreadPoolBuilder};

fn count(available: usize, requested: Option<usize>) -> usize {
    let available = available.max(1);
    let automatic = if available <= 2 {
        1
    } else {
        available.div_ceil(2).min(6)
    };
    requested
        .filter(|&n| n != 0)
        .unwrap_or(automatic)
        .min(available)
        .min(16)
}

pub(super) fn create() -> Option<ThreadPool> {
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    let requested = std::env::var("ORBITAL_THREADS")
        .ok()
        .and_then(|v| v.parse().ok());
    let n = count(available, requested);
    if n == 1 {
        return None;
    }
    match ThreadPoolBuilder::new()
        .num_threads(n)
        .thread_name(|id| format!("orbital-geometry-{id}"))
        .build()
    {
        Ok(pool) => Some(pool),
        Err(e) => {
            eprintln!("[graphics] using sequential geometry preparation ({e})");
            None
        }
    }
}

#[test]
fn geometry_budget_respects_small_machines_and_explicit_limits() {
    assert_eq!(count(1, None), 1);
    assert_eq!(count(2, None), 1);
    assert_eq!(count(4, None), 2);
    assert_eq!(count(8, None), 4);
    assert_eq!(count(16, None), 6);
    assert_eq!(count(16, Some(1)), 1);
    assert_eq!(count(4, Some(9)), 4);
    assert_eq!(count(128, Some(0)), 6);
    assert_eq!(count(128, Some(100)), 16);
}
