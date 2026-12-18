use std::io::{BufWriter, Write};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::export::{Message, Thread};

pub struct Mem {
    pub url: String,
    pub space: String,
}

pub enum Plan {
    Conflict,
    Unchanged,
    Write(usize),
}

impl Mem {
    pub fn connect(port: u16, name: Option<&str>) -> Result<Self> {
        let url = format!("http://127.0.0.1:{port}");
        let mut mem = Self { url, space: String::new() };
        let mut command = mem.command();
        command.args(["spaces", "show"]);
        match name {
            Some(name) => command.arg(name),
            None => command.args(["--space-id", "default"]),
        };
        let profile = run(command).with_context(|| {
            format!(
                "Cannot resolve the Space. Check the Space name and the Nowledge Mem server at {}.",
                mem.url
            )
        })?;
        mem.space = profile["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .context("Nowledge Mem returned no Space ID.")?
            .to_owned();
        Ok(mem)
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new("nmem");
        cmd.args(["--api-url", &self.url, "--json"])
            .env_remove("NMEM_SPACE")
            .env_remove("NMEM_SPACE_ID");
        cmd
    }

    fn page(&self, id: &str, offset: usize) -> Result<Option<Value>> {
        let output = self
            .command()
            .args([
                "threads",
                "show",
                id,
                "--space-id",
                &self.space,
                "--limit",
                "500",
                "--offset",
                &offset.to_string(),
            ])
            .output()
            .context("Cannot run nmem threads show.")?;
        if !output.status.success()
            && offset == 0
            && String::from_utf8_lossy(&output.stderr)
                .starts_with(&format!("error: /threads/{id} returned 404: Thread not found"))
        {
            return Ok(None);
        }
        ensure!(output.status.success(), "Cannot read the Nowledge Mem thread.");
        let page = parse(&output.stdout)?;
        ensure!(
            page["thread_id"] == id && page["space_id"] == self.space,
            "Thread or Space mismatch."
        );
        Ok(Some(page))
    }

    pub fn plan(&self, thread: &Thread) -> Result<Plan> {
        let Some(mut page) = self.page(&thread.id, 0)? else {
            return Ok(Plan::Write(0));
        };
        let total = page["total_messages"].as_u64().context("Missing thread size.")? as usize;
        if total == 0 || total > thread.messages.len() {
            return Ok(Plan::Conflict);
        }
        let source = format!("recall-{}", thread.source);
        let mut offset = 0;
        loop {
            if page["source"] != source || page["total_messages"] != total {
                return Ok(Plan::Conflict);
            }
            let messages = page["messages"].as_array().context("Missing thread messages.")?;
            ensure!(
                !messages.is_empty() && offset + messages.len() <= total,
                "Invalid thread page."
            );
            for saved in messages {
                let message = &thread.messages[offset];
                if saved["index"] != offset
                    || saved["role"] != message.role
                    || saved["content"] != message.content
                {
                    return Ok(Plan::Conflict);
                }
                offset += 1;
            }
            if offset == total {
                break;
            }
            page = self.page(&thread.id, offset)?.context("Thread disappeared during export.")?;
        }
        Ok(if total == thread.messages.len() { Plan::Unchanged } else { Plan::Write(total) })
    }

    pub fn import(&self, thread: &Thread, offset: usize) -> Result<()> {
        #[derive(Serialize)]
        struct Payload<'a> {
            title: &'a str,
            messages: &'a [Message],
        }
        let payload = Payload { title: &thread.title, messages: &thread.messages[offset..] };
        let file = tempfile::Builder::new().suffix(".json").tempfile()?;
        let mut writer = BufWriter::new(file.as_file());
        serde_json::to_writer(&mut writer, &payload)?;
        writer.flush()?;
        let mut command = self.command();
        command
            .args([
                "threads",
                "import",
                "--space-id",
                &self.space,
                "--id",
                &thread.id,
                "--source",
                &format!("recall-{}", thread.source),
                "--file",
            ])
            .arg(file.path());
        if offset > 0 {
            let mut digest = Sha256::new();
            serde_json::to_writer(&mut digest, &(&thread.id, offset, payload.messages))?;
            let key = format!("{:x}", digest.finalize());
            command.args([
                "--expected-message-count",
                &offset.to_string(),
                "--idempotency-key",
                &key,
            ]);
        }
        let reply =
            run(command).context("nmem threads import failed. Preview again before retrying.")?;
        let item = &reply["results"][0];
        ensure!(
            reply["success"] == true
                && reply["failed_count"] == 0
                && reply["results"].as_array().is_some_and(|items| items.len() == 1)
                && item["success"] == true
                && item["thread_id"] == thread.id
                && item["space_id"] == self.space
                && item["write_result_uncertain"] != true
                && item["partial_success"] != true
                && item["message_count"] == thread.messages.len()
                && item["messages_added"] == payload.messages.len(),
            "Nowledge Mem did not confirm the import. Preview again before retrying."
        );
        ensure!(
            matches!(self.plan(thread)?, Plan::Unchanged),
            "Stored messages differ from the export. Inspect the thread before retrying."
        );
        Ok(())
    }

    pub fn distill(&self, id: &str) -> Result<()> {
        let mut read = self.command();
        read.args(["threads", "show", id, "--limit", "1"]);
        let resolved = run(read)?;
        ensure!(
            resolved["thread_id"] == id && resolved["space_id"] == self.space,
            "Cannot resolve the thread in the selected Space for distillation."
        );
        let mut cmd = self.command();
        cmd.args(["threads", "distill", id]);
        let result = run(cmd)?;
        ensure!(
            result["success"] == true && result["thread_id"] == id,
            "Nowledge Mem did not confirm the distillation request."
        );
        Ok(())
    }
}

fn run(mut command: Command) -> Result<Value> {
    let output = command.output().context("Cannot run nmem. Install the Nowledge Mem CLI.")?;
    ensure!(output.status.success(), "nmem returned {}.", output.status);
    parse(&output.stdout)
}

fn parse(data: &[u8]) -> Result<Value> {
    serde_json::from_slice(data).ok().context("Expected JSON from nmem.")
}
