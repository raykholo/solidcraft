//! A compute worker of its own for history commands evaluated ahead of the page: undo and redo,
//! the history marker, features suppressed, reordered or deleted, parameters changed
//! (`deferred.rs` in the UI crate, [`solidcraft_engine::browser_ahead`]). The desktop computes
//! these on a thread while the window goes on; the browser has none, so the page sends them here
//! and goes on drawing. Not the Form CAD worker: a long evaluation would hold up its checks, and
//! this one keeps its session (and with it its evaluation cache) from one request to the next.
//! Home's samples are built here too, and open on the page with their model.
//!
//! While the start page sits quiet and no job waits, the worker also runs a short warm-up once
//! (`warm_up.rs`). It never takes the job's place: a job sent meanwhile is kept, and posted when
//! the piece running is done.
//!
//! Anything that goes wrong (the worker can't start, fails, takes too long, sends what isn't a
//! reply) answers `None`, and the page evaluates the command itself, as it did before.
use std::cell::RefCell;
use std::sync::mpsc::Sender;
use std::time::Duration;

use solidcraft_engine::Evaluated;
use solidcraft_web::{Kind, frame, read};
use wasm_bindgen::JsValue;

use crate::form_check_worker::Port;
use crate::warm_up::{Next, Turns};

/// Longest the page waits for one evaluation before computing it itself.
const TIMEOUT_MS: f64 = 10.0 * 60_000.0;

/// Who waits for the reply: a command's evaluation, or a whole design's bytes.
enum Done {
    Evaluated(Sender<Option<Evaluated>>),
    Design(Sender<Option<Vec<u8>>>),
}

impl Done {
    /// The worker's reply, or `None` when there is none.
    fn send(self, payload: Option<&[u8]>) {
        match self {
            Done::Evaluated(done) => {
                let evaluated = payload.map(solidcraft_engine::browser_ahead::evaluated).transpose().unwrap_or_else(|error| {
                    log::warn!("history worker: {error}");
                    None
                });
                let _ = done.send(evaluated);
            }
            Done::Design(done) => {
                let _ = done.send(payload.map(<[u8]>::to_vec));
            }
        }
    }
}

struct Job {
    id: u64,
    /// Until the worker is ready to take it.
    request: Option<Vec<u8>>,
    done: Done,
    deadline: f64,
}

#[derive(Default)]
struct State {
    port: Option<Port>,
    ready: bool,
    turns: Turns<Job>,
    last_id: u64,
}

pub(crate) struct AheadWorker {
    state: RefCell<State>,
    ctx: egui::Context,
}

fn now() -> Option<f64> {
    web_sys::window().and_then(|w| w.performance()).map(|p| p.now()).filter(|t| t.is_finite())
}

/// Whether this browser and device should spend anything on a warm-up nobody asked for.
fn warm_up_allowed() -> bool {
    let Some(window) = web_sys::window() else { return false };
    let get = |object: &JsValue, key: &str| js_sys::Reflect::get(object, &key.into()).ok().filter(|value| !value.is_undefined() && !value.is_null());
    let Some(navigator) = get(&window, "navigator") else { return false };
    let save_data = get(&navigator, "connection").and_then(|c| get(&c, "saveData")).and_then(|v| v.as_bool()).unwrap_or(false);
    let reduced_data = window.match_media("(prefers-reduced-data: reduce)").ok().flatten().is_some_and(|query| query.matches());
    let number = |key: &str| get(&navigator, key).and_then(|v| v.as_f64());
    crate::warm_up::allowed(save_data || reduced_data, number("hardwareConcurrency"), number("deviceMemory"))
}

impl AheadWorker {
    pub(crate) fn new(ctx: &egui::Context) -> Self {
        let state = State { turns: Turns::new(warm_up_allowed()), ..State::default() };
        Self { state: RefCell::new(state), ctx: ctx.clone() }
    }

    /// Each frame: send the next piece of the warm-up, once the start page has been quiet.
    /// `input`: this frame has some, or a pointer button is held.
    pub(crate) fn warm_up(&self, start_page: bool, input: bool) {
        let Some(clock) = now() else { return };
        let mut state = self.state.borrow_mut();
        match state.turns.observe(start_page, input, clock) {
            Next::Nothing => {}
            // Nothing else may draw a frame while the page sits idle.
            Next::Wait(ms) => self.ctx.request_repaint_after(Duration::from_secs_f64(ms / 1000.0)),
            Next::Send(piece) => {
                if let Err(error) = state.send_piece(piece, clock, &self.ctx) {
                    log::debug!("warm-up: {error}");
                    state.turns.stop_warm_up();
                }
            }
        }
    }

    /// Each frame: take the worker's reply, or give up on it.
    pub(crate) fn poll(&self) {
        let mut state = self.state.borrow_mut();
        if state.port.is_none() {
            return;
        }
        if let Err(error) = state.progress() {
            state.port = None;
            state.ready = false;
            let warming = state.turns.piece_running().is_some();
            state.turns.stop_warm_up();
            // The warm-up broke the worker: a job waiting behind it was never sent, and goes to
            // a new one.
            if warming {
                log::debug!("warm-up: {error}");
                if state.turns.job_mut().is_none() {
                    return;
                }
                if let Ok(port) = Port::open(&self.ctx) {
                    state.port = Some(port);
                    self.ctx.request_repaint();
                    return;
                }
            }
            log::warn!("history worker: {error}; the page evaluates the command itself");
            if let Some(job) = state.turns.take() {
                job.done.send(None);
            }
            self.ctx.request_repaint();
        }
    }
}

impl State {
    /// Send one piece of the warm-up, starting the worker first. Until it is ready this does
    /// nothing, and a later frame asks again.
    fn send_piece(&mut self, piece: u8, clock: f64, ctx: &egui::Context) -> Result<(), String> {
        if self.port.is_none() {
            self.port = Some(Port::open(ctx)?);
        }
        if !self.ready {
            return Ok(());
        }
        let id = self.last_id.checked_add(1).ok_or("no job ID left")?;
        let request = frame(Kind::WarmUp, id, &[piece])?;
        if !self.port.as_ref().is_some_and(|port| port.post(&request)) {
            return Err("could not send the request".into());
        }
        self.last_id = id;
        self.turns.piece_sent(id, clock);
        Ok(())
    }

    fn progress(&mut self) -> Result<(), String> {
        let clock = now().ok_or("no clock")?;
        let port = self.port.as_ref().ok_or("disconnected")?;
        if let Some(message) = port.receive() {
            let message = message?;
            match read(&message)? {
                (Kind::Ready, _, _) if !self.ready => self.ready = true,
                (Kind::Aheaded, id, payload) if self.ready => {
                    let job = self.turns.take().filter(|job| job.id == id && job.request.is_none()).ok_or("a reply to no request")?;
                    job.done.send(Some(payload));
                }
                (Kind::WarmedUp, id, _) if self.ready && self.turns.piece_done(id) => {}
                // A job waiting behind a piece isn't sent yet, so this failure is the piece's.
                (Kind::Failed, _, _) if self.ready && self.turns.piece_running().is_some() => self.turns.stop_warm_up(),
                // The worker could not evaluate it (the request is the page's to compute).
                (Kind::Failed, _, _) if self.ready => {
                    let job = self.turns.take().ok_or("a failure for no request")?;
                    job.done.send(None);
                }
                _ => return Err("unexpected message".into()),
            }
        }
        if self.turns.piece_overdue(clock) || self.turns.job_mut().is_some_and(|job| clock >= job.deadline) {
            return Err("timed out".into());
        }
        if self.ready
            && let Some(request) = self.turns.to_post().and_then(|job| job.request.take())
            && !port.post(&request)
        {
            return Err("could not send the request".into());
        }
        Ok(())
    }
}

impl solidcraft_ui_egui::deferred::BrowserAheadHost for AheadWorker {
    fn submit_ahead(&self, request: Vec<u8>, done: Sender<Option<Evaluated>>) -> bool {
        self.submit(request, Done::Evaluated(done))
    }

    fn submit_design(&self, request: Vec<u8>, done: Sender<Option<Vec<u8>>>) -> bool {
        self.submit(request, Done::Design(done))
    }
}

impl AheadWorker {
    fn submit(&self, request: Vec<u8>, done: Done) -> bool {
        let mut state = self.state.borrow_mut();
        // Only another job refuses one: a warm-up piece running doesn't.
        if state.turns.job_mut().is_some() {
            return false;
        }
        let Some(clock) = now() else { return false };
        let Some(id) = state.last_id.checked_add(1) else { return false };
        let Ok(request) = frame(Kind::Ahead, id, &request) else { return false };
        if state.port.is_none() {
            match Port::open(&self.ctx) {
                Ok(port) => state.port = Some(port),
                Err(error) => {
                    log::warn!("history worker: {error}");
                    return false;
                }
            }
        }
        state.last_id = id;
        let accepted = state.turns.accept(Job { id, request: Some(request), done, deadline: clock + TIMEOUT_MS });
        self.ctx.request_repaint();
        accepted
    }
}
