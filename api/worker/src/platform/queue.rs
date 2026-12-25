use async_trait::async_trait;
use sl_core::{Error, Job, Result, ports::JobQueue};
use worker::{
    BatchMessageBuilder, Env, QueueContentType, RawMessageBuilder, send::IntoSendFuture,
    wasm_bindgen::JsValue,
};

/// <https://developers.cloudflare.com/queues/platform/limits/>: at most 100 messages and 256 KB in one call, 128 KB
/// in one message, with up to 100 bytes of the platform's own in each.
const MAX_MESSAGES: usize = 100;
const MAX_BATCH_BYTES: usize = 256_000;
const MAX_MESSAGE_BYTES: usize = 128_000;
const OVERHEAD_BYTES: usize = 100;

pub struct Jobs(pub Env);

/// Jobs as JSON text, in batches the platform accepts. Text, so that a consumer reads exactly what was written.
fn batches(jobs: &[Job]) -> Result<Vec<Vec<String>>> {
    let mut batches: Vec<Vec<String>> = Vec::new();
    let mut room = 0;
    for job in jobs {
        let text = serde_json::to_string(job).map_err(|_| Error::Internal("unwritable job"))?;
        let size = text.len() + OVERHEAD_BYTES;
        if size > MAX_MESSAGE_BYTES {
            return Err(Error::Internal("job too big for the queue"));
        }
        match batches.last_mut().filter(|batch| batch.len() < MAX_MESSAGES && size <= room) {
            Some(batch) => {
                batch.push(text);
                room -= size;
            }
            None => {
                batches.push(vec![text]);
                room = MAX_BATCH_BYTES - size;
            }
        }
    }
    Ok(batches)
}

impl Jobs {
    /// `text` is a job as [`batches`] writes it.
    pub async fn send_later(&self, text: JsValue, delay_secs: u32) -> Result<()> {
        let queue = self.0.queue("JOBS").map_err(|_| Error::Storage("no queue"))?;
        let message = RawMessageBuilder::new(text).delay_seconds(delay_secs);
        let sent = queue.send_raw(message.build_with_content_type(QueueContentType::Text)).await;
        sent.map_err(|_| Error::Storage("queue"))
    }
}

#[async_trait]
impl JobQueue for Jobs {
    /// When a later batch fails the earlier ones stay sent. Jobs are safe to run twice.
    async fn send(&self, jobs: &[Job]) -> Result<()> {
        let queue = self.0.queue("JOBS").map_err(|_| Error::Storage("no queue"))?;
        for batch in batches(jobs)? {
            let send = async {
                let messages = batch.iter().map(|text| {
                    RawMessageBuilder::new(JsValue::from_str(text))
                        .build_with_content_type(QueueContentType::Text)
                });
                queue.send_raw_batch(BatchMessageBuilder::new().messages(messages).build()).await
            };
            send.into_send().await.map_err(|_| Error::Storage("queue"))?;
        }
        Ok(())
    }
}
