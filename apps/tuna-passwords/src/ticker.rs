//! Calls the app at a time it picks, and sleeps until then.

use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::time::Instant;

pub struct Ticker(Sender<Option<Instant>>);

impl Ticker {
    pub fn new(f: impl Fn() + Send + 'static) -> Self {
        let (sender, times) = channel::<Option<Instant>>();
        std::thread::spawn(move || {
            let mut next = None;
            loop {
                let heard = match next {
                    None => times.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    Some(at) => {
                        times.recv_timeout(Instant::saturating_duration_since(&at, Instant::now()))
                    }
                };
                match heard {
                    Ok(at) => next = at,
                    Err(RecvTimeoutError::Timeout) => {
                        next = None;
                        f();
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        });
        Self(sender)
    }

    /// The next time to call, instead of the one before. None is never.
    pub fn at(&self, time: Option<Instant>) {
        let _ = self.0.send(time);
    }
}
