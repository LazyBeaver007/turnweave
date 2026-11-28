use std::{
    env,
    io::{self, Write},
};

use realtime_ai_runtime::{Pipeline, PipelineError, gemini::Gemini};

const USAGE: &str = "Usage: realtime-gemini-cli [--offline] <prompt>";

#[tokio::main]
async fn main() -> Result<(), PipelineError> {
    let mut args = env::args().skip(1).peekable();
    if args
        .peek()
        .is_some_and(|arg| arg == "--help" || arg == "-h")
    {
        println!("{USAGE}");
        return Ok(());
    }

    let offline = args.next_if(|arg| arg == "--offline").is_some();
    let prompt = args.collect::<Vec<_>>().join(" ");
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, USAGE).into());
    }

    let input = Pipeline::once(prompt.to_owned());
    let mut output = if offline {
        input.map(|prompt| format!("Received prompt: {prompt}"))
    } else {
        let gemini =
            Gemini::from_env()?.with_system_instruction("Give a concise, practical answer.");
        input.then(gemini)
    };

    let mut stdout = io::stdout().lock();
    while let Some(chunk) = output.next().await {
        write!(stdout, "{}", chunk?)?;
        stdout.flush()?;
    }
    writeln!(stdout)?;
    Ok(())
}
