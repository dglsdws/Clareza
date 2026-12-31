//! Work done outside the window, so as not to freeze it.

use eframe::egui;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// Something running in the background, which answers once.
pub(super) struct Job<T>(Receiver<T>);

pub(super) enum Poll<T> {
    Waiting,
    Ready(T),
    /// It stopped in the middle: there will be no answer.
    Crashed,
}

impl<T: Send + 'static> Job<T> {
    /// Starts it. The window is drawn again when it finishes.
    pub fn start(ctx: &egui::Context, work: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Whoever asked may have given up.
            let _ = tx.send(work());
            ctx.request_repaint();
        });
        Self(rx)
    }

    pub fn poll(&self) -> Poll<T> {
        match self.0.try_recv() {
            Ok(done) => Poll::Ready(done),
            Err(TryRecvError::Empty) => Poll::Waiting,
            Err(TryRecvError::Disconnected) => Poll::Crashed,
        }
    }
}
