use std::io::{self, Write};

use realtime_ai_runtime::{Pipeline, PipelineError, gemini::Gemini};

#[tokio::main]
async fn main() -> Result<(), PipelineError> {
    let prompt = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if prompt.trim().is_empty() {
        return Err(io::Error::other("Pass a prompt after --").into());
    }

    let gemini = Gemini::from_env()?.with_system_instruction("Give a concise, practical answer.");
    let mut pipeline = Pipeline::once(prompt).then(gemini);
    let mut output = io::stdout().lock();
    while let Some(chunk) = pipeline.next().await {
        write!(output, "{}", chunk?)?;
        output.flush()?;
    }
    writeln!(output)?;
    Ok(())
}
