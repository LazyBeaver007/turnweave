//! An explicit tool allowlist with independent, cancellable calls.

use std::{
    collections::HashMap, future::Future, io, num::NonZeroUsize, pin::Pin, sync::Arc,
    time::Duration,
};

use serde::Serialize;
use serde_json::{Value, json};
use tokio::{
    task::{AbortHandle, JoinSet},
    time::timeout,
};

use crate::{
    PipelineError,
    session::{Receiver, Sender},
    speech::SpeechInput,
};

type Reply = Result<Value, PipelineError>;
type Handler = Arc<dyn Fn(Value) -> Pin<Box<dyn Future<Output = Reply> + Send>> + Send + Sync>;

#[derive(Clone, Debug, Serialize)]
pub struct ToolDeclaration {
    pub name: String,
    pub description: String,
    pub parameters: Value,
}

#[derive(Debug)]
pub enum ToolRequest {
    Call {
        id: String,
        name: String,
        args: Value,
    },
    Cancel {
        ids: Vec<String>,
    },
}

#[derive(Default)]
pub struct Tools {
    entries: HashMap<String, (ToolDeclaration, Handler)>,
}

impl Tools {
    pub fn register<F, Fut>(
        &mut self,
        declaration: ToolDeclaration,
        handler: F,
    ) -> Result<(), PipelineError>
    where
        F: Fn(Value) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Reply> + Send + 'static,
    {
        let name = &declaration.name;
        if name.is_empty()
            || name.len() > 64
            || !name.as_bytes()[0].is_ascii_alphabetic()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || self.entries.contains_key(name)
        {
            return Err(io::Error::other("Tool names must be unique, 1–64 ASCII letters, digits or underscores, starting with a letter").into());
        }
        self.entries.insert(
            name.clone(),
            (declaration, Arc::new(move |args| Box::pin(handler(args)))),
        );
        Ok(())
    }

    pub fn declarations(&self) -> Vec<ToolDeclaration> {
        let mut declarations: Vec<_> = self
            .entries
            .values()
            .map(|(item, _)| item.clone())
            .collect();
        declarations.sort_by(|a, b| a.name.cmp(&b.name));
        declarations
    }

    /// Run registered tools independently of the speech actor. The queue and
    /// worker count are bounded. Closing requests drains active work.
    pub async fn run(
        self,
        mut requests: Receiver<ToolRequest>,
        speech: Sender<SpeechInput>,
        limit: NonZeroUsize,
        deadline: Duration,
    ) -> Result<(), PipelineError> {
        let mut jobs = JoinSet::new();
        let mut active: HashMap<String, AbortHandle> = HashMap::new();
        let mut accepting = true;
        while accepting || !jobs.is_empty() {
            tokio::select! {
                request = requests.recv(), if accepting => match request {
                    Some(ToolRequest::Call { id, name, args }) => {
                        if active.contains_key(&id) {
                            continue;
                        }
                        if let Some((_, handler)) = self.entries.get(&name).filter(|_| jobs.len() < limit.get()) {
                            let handler = Arc::clone(handler);
                            let call_id = id.clone();
                            let task = jobs.spawn(async move {
                                let response = match timeout(deadline, handler(args)).await {
                                    Ok(Ok(value)) => json!({"result": value}),
                                    Ok(Err(_)) => json!({"error": "tool failed"}),
                                    Err(_) => json!({"error": "tool timed out"}),
                                };
                                (call_id, name, response)
                            });
                            active.insert(id, task);
                        } else {
                            let failure = if self.entries.contains_key(&name) { "tool workers are busy" } else { "unknown tool" };
                            if speech.send(SpeechInput::ToolResult { id, name, response: json!({"error": failure}) }).await.is_err() {
                                return Ok(());
                            }
                        }
                    }
                    Some(ToolRequest::Cancel { ids }) => {
                        for id in ids {
                            if let Some(task) = active.remove(&id) {
                                task.abort();
                            }
                        }
                    }
                    None => accepting = false,
                },
                completion = jobs.join_next_with_id(), if !jobs.is_empty() => {
                    match completion {
                        Some(Ok((task, (id, name, response)))) if active.get(&id).is_some_and(|active| active.id() == task) => {
                            active.remove(&id);
                            if speech.send(SpeechInput::ToolResult { id, name, response }).await.is_err() {
                                return Ok(());
                            }
                        }
                        Some(Err(error)) if error.is_panic() => return Err(error.into()),
                        _ => {}
                    }
                }
            }
        }
        Ok(())
    }
}
