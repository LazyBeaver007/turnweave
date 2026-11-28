use std::pin::Pin;
use std::task::Poll;

use futures_core::Stream;
use realtime_ai_runtime::{Frames, Pipeline, Processor};

#[derive(Default)]
struct Accumulate(u32);

impl Processor<u32> for Accumulate {
    type Output = u32;

    fn process(&mut self, input: u32) -> Frames<u32> {
        self.0 += input;
        let total = self.0;
        Box::pin(async_stream::try_stream! {
            yield total;
            yield total * 2;
        })
    }
}

#[tokio::test]
async fn preserves_stage_state_and_yields_multiple_frames() {
    let source = Box::pin(async_stream::try_stream! {
        yield 1;
        yield 2;
    });
    let mut pipeline = Pipeline::from_stream(source)
        .then(Accumulate::default())
        .map(|x| x + 1);
    let mut output = Vec::new();
    while let Some(value) = pipeline.next().await {
        output.push(value.unwrap());
    }
    assert_eq!(output, [2, 3, 4, 7]);
}

#[tokio::test]
async fn propagates_errors_and_stops_polling_the_source() {
    struct FailingSource;
    impl Stream for FailingSource {
        type Item = Result<u32, realtime_ai_runtime::PipelineError>;

        fn poll_next(
            self: Pin<&mut Self>,
            _: &mut std::task::Context<'_>,
        ) -> Poll<Option<Self::Item>> {
            Poll::Ready(Some(Err(std::io::Error::other("source failed").into())))
        }
    }

    let mut pipeline = Pipeline::from_stream(Box::pin(FailingSource)).then(Accumulate::default());
    assert_eq!(
        pipeline.next().await.unwrap().unwrap_err().to_string(),
        "source failed"
    );
    assert!(pipeline.next().await.is_none());
}
