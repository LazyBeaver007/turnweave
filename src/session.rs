//! Bounded, typed ports and supervised concurrent actors.

use std::{
    future::Future,
    io,
    num::NonZeroUsize,
    time::{Duration, Instant},
};

use tokio::{
    sync::{broadcast, mpsc},
    task::JoinSet,
};

use crate::PipelineError;

pub use tokio::sync::mpsc::{Receiver, Sender};

pub fn port<T>(capacity: NonZeroUsize) -> (Sender<T>, Receiver<T>) {
    mpsc::channel(capacity.get())
}

#[derive(Clone, Debug)]
pub struct Trace {
    pub actor: &'static str,
    pub elapsed: Duration,
    pub event: Lifecycle,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lifecycle {
    Started,
    Finished,
    Failed,
    Cancelled,
}

struct Span {
    actor: &'static str,
    start: Instant,
    trace: broadcast::Sender<Trace>,
    finished: bool,
}

impl Span {
    fn finish(mut self, event: Lifecycle) {
        self.emit(event);
        self.finished = true;
    }

    fn emit(&self, event: Lifecycle) {
        let _ = self.trace.send(Trace {
            actor: self.actor,
            elapsed: self.start.elapsed(),
            event,
        });
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        if !self.finished {
            self.emit(Lifecycle::Cancelled);
        }
    }
}

pub struct Session {
    actors: JoinSet<Result<(), PipelineError>>,
    trace: broadcast::Sender<Trace>,
    start: Instant,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self {
            actors: JoinSet::new(),
            trace: broadcast::channel(128).0,
            start: Instant::now(),
        }
    }

    /// Observers may lag or disconnect without slowing the session.
    pub fn subscribe(&self) -> broadcast::Receiver<Trace> {
        self.trace.subscribe()
    }

    pub fn spawn<F>(&mut self, actor: &'static str, work: F)
    where
        F: Future<Output = Result<(), PipelineError>> + Send + 'static,
    {
        let span = Span {
            actor,
            start: self.start,
            trace: self.trace.clone(),
            finished: false,
        };
        self.actors.spawn(async move {
            span.emit(Lifecycle::Started);
            let result = work.await;
            span.finish(if result.is_ok() {
                Lifecycle::Finished
            } else {
                Lifecycle::Failed
            });
            result.map_err(|error| io::Error::other(format!("{actor}: {error}")).into())
        });
    }

    /// Wait until all actors finish. Failure cancels and joins the remaining actors.
    /// Taking a mutable borrow makes this wait safe to use in a select loop.
    pub async fn wait(&mut self) -> Result<(), PipelineError> {
        while let Some(result) = self.actors.join_next().await {
            let error = match result {
                Ok(Ok(())) => continue,
                Ok(Err(error)) => error,
                Err(error) => error.into(),
            };
            self.shutdown().await;
            return Err(error);
        }
        Ok(())
    }

    pub async fn shutdown(&mut self) {
        self.actors.shutdown().await;
    }
}
