use async_stream::try_stream;
use realtime_ai_runtime::{Frames, Pipeline, PipelineError, Processor};

struct Words;

impl Processor<String> for Words {
    type Output = String;

    fn process(&mut self, input: String) -> Frames<String> {
        Box::pin(try_stream! {
            for word in input.split_whitespace() {
                yield word.to_owned();
            }
        })
    }
}

#[tokio::main]
async fn main() -> Result<(), PipelineError> {
    let mut pipeline = Pipeline::once("hello pipeline".to_owned())
        .then(Words)
        .map(|word| word.to_uppercase());
    while let Some(word) = pipeline.next().await {
        println!("{}", word?);
    }
    Ok(())
}
