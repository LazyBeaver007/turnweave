//! Compose typed streaming processors with backpressure and cancellation.

use std::{error::Error, future::poll_fn, pin::Pin};

use async_stream::try_stream;
use futures_core::Stream;

pub mod gemini;
pub mod live;
pub mod session;
pub mod speech;
pub mod tools;

pub type PipelineError = Box<dyn Error + Send + Sync>;
pub type Frames<T> = Pin<Box<dyn Stream<Item = Result<T, PipelineError>> + Send>>;

/// A processor can emit zero or more outputs for each input. Its state lives
/// for as long as the owning pipeline stage.
pub trait Processor<I>: Send + 'static {
    type Output: Send + 'static;

    fn process(&mut self, input: I) -> Frames<Self::Output>;
}

pub struct Pipeline<T> {
    frames: Frames<T>,
}

impl<T: Send + 'static> Pipeline<T> {
    pub fn from_stream(frames: Frames<T>) -> Self {
        Self { frames }
    }

    pub fn once(frame: T) -> Self {
        Self::from_stream(Box::pin(try_stream! { yield frame; }))
    }

    /// Connect a processor. Inputs are processed in order, and errors end
    /// the pipeline. Dropping the output drops its upstream stages.
    pub fn then<P: Processor<T>>(self, mut processor: P) -> Pipeline<P::Output> {
        let mut upstream = self.frames;
        Pipeline::from_stream(Box::pin(try_stream! {
            while let Some(input) = poll_fn(|cx| upstream.as_mut().poll_next(cx)).await {
                let mut output = processor.process(input?);
                while let Some(frame) = poll_fn(|cx| output.as_mut().poll_next(cx)).await {
                    yield frame?;
                }
            }
        }))
    }

    /// Apply a synchronous transform to each frame.
    pub fn map<U, F>(self, mut transform: F) -> Pipeline<U>
    where
        U: Send + 'static,
        F: FnMut(T) -> U + Send + 'static,
    {
        let mut upstream = self.frames;
        Pipeline::from_stream(Box::pin(try_stream! {
            while let Some(frame) = poll_fn(|cx| upstream.as_mut().poll_next(cx)).await {
                yield transform(frame?);
            }
        }))
    }

    pub async fn next(&mut self) -> Option<Result<T, PipelineError>> {
        poll_fn(|cx| self.frames.as_mut().poll_next(cx)).await
    }
}
