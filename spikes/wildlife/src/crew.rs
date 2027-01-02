//! **A few threads that wait for work between ticks**, for `MindBrain::decide_all`. A tick's work is a fraction of a millisecond, about what it
//! costs to start a thread or wake one, so these stay up and look out for the next piece for a while before they lie down.
//!
//! The standard library's scoped threads would need no `unsafe`, but starting one each tick took back what the second thread gave.

use std::cell::UnsafeCell;
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::*};
use std::sync::Arc;
use std::thread::JoinHandle;

/// How often a thread looks for the next piece of work before it lies down: some 0.1 ms.
const LOOKS: u32 = 4_000;

/// What every thread runs: borrowed for one `Crew::run`, whatever its true lifetime (see `Crew::run` for why that holds).
type Job = &'static (dyn Fn() + Sync);

struct Board {
    /// The piece of work under way. Written only by `run` while no thread is at one (`left` is 0), read only by threads counted in `left`.
    job: UnsafeCell<Option<Job>>,
    /// Which piece it is: raised once the job is written.
    piece: AtomicUsize,
    /// Threads that have not finished it.
    left: AtomicUsize,
    failed: AtomicBool,
    stop: AtomicBool,
}
// SAFETY: `job` is the only part that isn't Sync by itself; who may touch it when is said on it, and `piece` and `left` order the two.
unsafe impl Sync for Board {}

struct Hand { thread: Option<JoinHandle<()>>, asleep: Arc<AtomicBool> }

pub struct Crew {
    board: Arc<Board>,
    hands: Vec<Hand>,
    /// How many threads it was asked for: it may have got fewer.
    pub asked: usize,
}

impl Crew {
    /// `n` threads besides the caller's own, or as many as the system will start.
    pub fn new(n: usize) -> Crew {
        let board = Arc::new(Board { job: UnsafeCell::new(None), piece: AtomicUsize::new(0), left: AtomicUsize::new(0), failed: AtomicBool::new(false), stop: AtomicBool::new(false) });
        let hands = (0..n).map_while(|_| {
            let asleep = Arc::new(AtomicBool::new(false));
            let (b, a) = (board.clone(), asleep.clone());
            let thread = std::thread::Builder::new().spawn(move || wait_and_work(&b, &a)).ok()?;
            Some(Hand { thread: Some(thread), asleep })
        }).collect();
        Crew { board, hands, asked: n }
    }

    /// Run `job` once on every thread and on this one, and come back when all are done. If any of them panicked, so does this: with the
    /// caller's own message, or with one that says it was another thread.
    pub fn run(&mut self, job: &(dyn Fn() + Sync)) {
        let b = &*self.board;
        // SAFETY: the job outlives its use: no path leaves this function before `left` is back at 0, after which no thread reads it again. This
        // thread's own panic is caught, and theirs are caught in `wait_and_work`. `&mut self` keeps a second `run` out until then.
        unsafe { *b.job.get() = Some(std::mem::transmute::<&(dyn Fn() + Sync), Job>(job)); }
        b.left.store(self.hands.len(), Relaxed);
        b.piece.fetch_add(1, SeqCst);
        for h in &self.hands { if h.asleep.load(SeqCst) { h.thread.as_ref().unwrap().thread().unpark(); } }
        let mine = catch_unwind(AssertUnwindSafe(job));
        let mut looks = 0u32;
        while b.left.load(Acquire) > 0 {
            looks += 1;
            // (With fewer cores than threads, the one waited for may need this core.)
            if looks > LOOKS { std::thread::yield_now(); } else { std::hint::spin_loop(); }
        }
        // SAFETY: as above: nobody is at it.
        unsafe { *b.job.get() = None; }
        // (Taken down first, so that the next piece of work isn't blamed for this one.)
        let theirs = b.failed.swap(false, Relaxed);
        if let Err(e) = mine { resume_unwind(e); }
        assert!(!theirs, "a thread of the crew panicked");
    }
}

fn wait_and_work(b: &Board, asleep: &AtomicBool) {
    let mut done = 0;
    loop {
        let mut looks = 0;
        while b.piece.load(Acquire) == done && !b.stop.load(Relaxed) {
            looks += 1;
            if looks < LOOKS { std::hint::spin_loop(); continue; }
            // (Says that it sleeps, then looks once more: whoever raises `piece` after that sees it asleep and wakes it.)
            asleep.store(true, SeqCst);
            if b.piece.load(SeqCst) == done && !b.stop.load(SeqCst) { std::thread::park(); }
            asleep.store(false, SeqCst);
        }
        if b.stop.load(Relaxed) { return; }
        done = b.piece.load(Acquire);
        // SAFETY: this thread is counted in `left`, so the job is written and `run` still waits (`Crew::run`).
        let job = unsafe { (*b.job.get()).expect("a piece of work") };
        if catch_unwind(AssertUnwindSafe(job)).is_err() { b.failed.store(true, Relaxed); }
        b.left.fetch_sub(1, Release);
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        self.board.stop.store(true, SeqCst);
        for h in &mut self.hands { if let Some(t) = h.thread.take() { t.thread().unpark(); let _ = t.join(); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// Many short pieces of work, borrowed from the caller, each done once and all by the time `run` comes back; with pauses long enough for
    /// the threads to lie down.
    #[test]
    fn every_piece_is_done_before_it_comes_back() {
        for n in [0, 1, 3] {
            let mut c = Crew::new(n);
            for k in 0..3_000u64 {
                let mut out = [0u64; 50];
                { let work = Mutex::new(out.iter_mut().enumerate()); c.run(&|| loop { let Some((i, x)) = work.lock().unwrap().next() else { break }; *x += k + i as u64; }); }
                assert!(out.iter().enumerate().all(|(i, &x)| x == k + i as u64), "piece {k} on {n} threads");
                if k % 500 == 0 { std::thread::sleep(std::time::Duration::from_millis(5)); }
            }
        }
    }

    /// A panic on any thread, or on all at once, comes back to the caller, and the crew works on after it.
    #[test]
    fn a_panic_comes_back() {
        let mut c = Crew::new(2);
        let here = std::thread::current().id();
        for (mine, theirs) in [(true, false), (false, true), (true, true)] {
            let r = catch_unwind(AssertUnwindSafe(|| c.run(&|| if if std::thread::current().id() == here { mine } else { theirs } { panic!("on purpose") })));
            assert!(r.is_err());
            let n = AtomicUsize::new(0);
            c.run(&|| { n.fetch_add(1, Relaxed); });
            assert_eq!(n.into_inner(), 3);
        }
    }
}
