//! When the history worker (`ahead_worker.rs`) warms the app's code up
//! ([`solidcraft_engine::browser_ahead::warm_up`]), and how that stays out of a real job's way.
//! No browser types here, so the desktop tests it.
//!
//! The worker does one thing at a time. A warm-up piece is sent only while there is no job, and
//! doesn't occupy the job's place: a job arriving meanwhile is accepted as always, and posted
//! once the piece is done.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

use solidcraft_engine::browser_ahead::WARM_UP_PIECES;

/// How long the start page is up without input before the first piece goes.
const QUIET_MS: f64 = 1000.0;
/// Longest one piece may keep a job waiting before the worker is given up.
const PIECE_TIMEOUT_MS: f64 = 20_000.0;

/// Not where the person asks to save data, or on a small device. A browser that doesn't say how
/// many cores or how much memory there is, is not held to be small.
pub(crate) fn allowed(save_data: bool, cores: Option<f64>, memory_gb: Option<f64>) -> bool {
    !save_data && cores.is_none_or(|cores| cores > 2.0) && memory_gb.is_none_or(|gb| gb > 2.0)
}

/// What to do about the warm-up this frame.
#[derive(Debug, PartialEq)]
pub(crate) enum Next {
    Nothing,
    /// Look again after this many milliseconds.
    Wait(f64),
    Send(u8),
}

/// The worker's one job, and the warm-up that runs while it has none. Once per page load.
pub(crate) struct Turns<J> {
    job: Option<J>,
    /// The next piece; [`WARM_UP_PIECES`] when there is none left.
    next: u8,
    /// The piece the worker has, and when it is overdue.
    running: Option<(u64, f64)>,
    quiet_since: Option<f64>,
}

impl<J> Default for Turns<J> {
    fn default() -> Self {
        Self::new(false)
    }
}

impl<J> Turns<J> {
    pub(crate) fn new(warm_up: bool) -> Self {
        Self { job: None, next: if warm_up { 0 } else { WARM_UP_PIECES }, running: None, quiet_since: None }
    }

    /// Take a job, unless there is one already.
    pub(crate) fn accept(&mut self, job: J) -> bool {
        let free = self.job.is_none();
        if free {
            self.job = Some(job);
        }
        free
    }

    pub(crate) fn job_mut(&mut self) -> Option<&mut J> {
        self.job.as_mut()
    }

    pub(crate) fn take(&mut self) -> Option<J> {
        self.job.take()
    }

    /// The job, when the worker is free to be sent it.
    pub(crate) fn to_post(&mut self) -> Option<&mut J> {
        if self.running.is_some() { None } else { self.job.as_mut() }
    }

    /// Each frame: whether the start page is up, and whether there is input.
    pub(crate) fn observe(&mut self, start_page: bool, input: bool, now: f64) -> Next {
        if self.next >= WARM_UP_PIECES {
            return Next::Nothing;
        }
        if !start_page || self.job.is_some() {
            self.quiet_since = None;
            return Next::Nothing;
        }
        if input {
            self.quiet_since = Some(now);
        }
        let since = *self.quiet_since.get_or_insert(now);
        if self.running.is_some() {
            return Next::Nothing;
        }
        let left = QUIET_MS - (now - since);
        if left > 0.0 { Next::Wait(left) } else { Next::Send(self.next) }
    }

    /// The piece [`Self::observe`] asked for is with the worker.
    pub(crate) fn piece_sent(&mut self, id: u64, now: f64) {
        self.running = Some((id, now + PIECE_TIMEOUT_MS));
        self.next = self.next.saturating_add(1);
    }

    pub(crate) fn piece_running(&self) -> Option<u64> {
        self.running.map(|(id, _)| id)
    }

    pub(crate) fn piece_overdue(&self, now: f64) -> bool {
        self.running.is_some_and(|(_, deadline)| now >= deadline)
    }

    /// The worker's reply to a piece: false if it isn't the one running.
    pub(crate) fn piece_done(&mut self, id: u64) -> bool {
        let ours = self.piece_running() == Some(id);
        if ours {
            self.running = None;
        }
        ours
    }

    /// Something failed: no more pieces on this page.
    pub(crate) fn stop_warm_up(&mut self) {
        self.next = WARM_UP_PIECES;
        self.running = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_devices_and_data_savers_are_left_alone() {
        assert!(allowed(false, None, None));
        assert!(allowed(false, Some(8.0), Some(4.0)));
        assert!(!allowed(true, Some(8.0), Some(8.0)));
        assert!(!allowed(false, Some(2.0), None));
        assert!(!allowed(false, None, Some(2.0)));
        assert_eq!(Turns::<()>::new(false).observe(true, false, 1e9), Next::Nothing);
    }

    #[test]
    fn pieces_wait_for_a_quiet_start_page_and_run_once() {
        let mut turns = Turns::<()>::new(true);
        assert_eq!(turns.observe(false, false, 0.0), Next::Nothing);
        assert_eq!(turns.observe(true, false, 100.0), Next::Wait(QUIET_MS));
        assert_eq!(turns.observe(true, true, 600.0), Next::Wait(QUIET_MS), "input starts the wait again");
        assert_eq!(turns.observe(true, false, 1500.0), Next::Wait(100.0));
        let mut now = 600.0 + QUIET_MS;
        for piece in 0..WARM_UP_PIECES {
            assert_eq!(turns.observe(true, false, now), Next::Send(piece));
            turns.piece_sent(u64::from(piece) + 1, now);
            assert_eq!(turns.observe(true, false, now), Next::Nothing, "one at a time");
            assert!(!turns.piece_done(99));
            assert!(turns.piece_done(u64::from(piece) + 1));
            now += 50.0;
        }
        assert_eq!(turns.observe(true, false, now + 1e6), Next::Nothing);
    }

    #[test]
    fn a_job_during_the_warm_up_is_neither_refused_nor_lost() {
        let mut turns = Turns::new(true);
        turns.observe(true, false, 0.0);
        assert_eq!(turns.observe(true, false, QUIET_MS), Next::Send(0));
        turns.piece_sent(1, QUIET_MS);
        assert!(turns.accept("job"), "a piece running doesn't refuse a job");
        assert!(!turns.accept("another"), "a job waiting does, as before");
        assert_eq!(turns.job_mut().copied(), Some("job"));
        assert!(turns.to_post().is_none(), "not posted while the piece runs");
        assert_eq!(turns.observe(true, false, 2.0 * QUIET_MS), Next::Nothing);
        assert!(turns.piece_done(1));
        assert_eq!(turns.to_post().copied(), Some("job"));
        assert_eq!(turns.observe(true, false, 3.0 * QUIET_MS), Next::Nothing, "no piece while there is a job");
        assert_eq!(turns.take(), Some("job"));
        // Quiet is counted again from there.
        assert_eq!(turns.observe(true, false, 4.0 * QUIET_MS), Next::Wait(QUIET_MS));
    }

    #[test]
    fn a_failed_or_stuck_piece_ends_the_warm_up_and_keeps_the_job() {
        let mut turns = Turns::new(true);
        turns.piece_sent(1, 0.0);
        assert!(turns.accept("job"));
        assert!(!turns.piece_overdue(PIECE_TIMEOUT_MS - 1.0));
        assert!(turns.piece_overdue(PIECE_TIMEOUT_MS));
        turns.stop_warm_up();
        assert!(!turns.piece_overdue(PIECE_TIMEOUT_MS));
        assert_eq!(turns.to_post().copied(), Some("job"));
        assert_eq!(turns.take(), Some("job"));
        assert_eq!(turns.observe(true, false, 1e9), Next::Nothing);
    }
}
