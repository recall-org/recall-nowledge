use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Options;

#[derive(Deserialize)]
struct Record {
    record_type: String,
    schema_version: u32,
    session: Session,
    messages: Vec<Turn>,
}

#[derive(Deserialize)]
struct Session {
    source: String,
    id: String,
    title: String,
    repo_remote: Option<String>,
    topology: Topology,
    #[serde(default)]
    local_only: bool,
}

#[derive(Deserialize)]
struct Topology {
    thread_role: Option<String>,
}

#[derive(Deserialize)]
struct Turn {
    seq: u32,
    role: String,
    content: String,
    timestamp: Option<i64>,
}

#[derive(Serialize)]
pub struct Message {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    timestamp: Option<String>,
}

pub struct Thread {
    pub id: String,
    pub source: String,
    pub title: String,
    pub messages: Vec<Message>,
}

pub enum Entry {
    Skip,
    Native(String),
    Import(Thread),
}

pub struct Export {
    pub repository: String,
    reader: BufReader<File>,
}

impl Export {
    pub fn open(options: &Options) -> Result<Self> {
        let mut command =
            Command::new(env::var_os("RECALL_BIN").unwrap_or_else(|| "recall".into()));
        command.args([
            "export",
            "--project",
            ".",
            "--with-scope",
            "--include",
            "metadata,messages",
            "--limit",
            "0",
            "--redact-secrets",
            "--strip-host-paths",
        ]);
        if let Some(time) = &options.time {
            command.args(["--time", time]);
        }
        if let Some(source) = &options.source {
            command.args(["--source", source]);
        }
        let mut file = tempfile::tempfile()?;
        let status = command
            .stdout(file.try_clone()?)
            .stderr(Stdio::null())
            .status()
            .context("Cannot run Recall. Install Recall or set RECALL_BIN.")?;
        ensure!(
            status.success(),
            "Recall export failed. Check the Recall version, index, source and time range."
        );
        file.rewind()?;
        let mut reader = BufReader::new(file);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let header: Value =
            serde_json::from_str(&line).ok().context("Recall did not return a scope.")?;
        ensure!(
            header["record_type"] == "scope" && header["protocol_version"] == 2,
            "Expected a Recall protocol 2 export with a scope."
        );
        let scope = &header["scope"];
        let remote = scope["repository"]["remote"].as_str().unwrap_or_default();
        ensure!(
            scope["kind"] == "repository" && !remote.is_empty(),
            "Run backfill in a Git checkout with a network origin."
        );
        Ok(Self { repository: remote.to_owned(), reader })
    }

    pub fn entries(self, space: &str, source: Option<&str>) -> impl Iterator<Item = Result<Entry>> {
        self.reader.lines().enumerate().map(move |(index, line)| {
            let record: Record = serde_json::from_str(&line?)
                .ok()
                .with_context(|| format!("Invalid Recall session on line {}.", index + 2))?;
            record.select(&self.repository, space, source)
        })
    }
}

impl Record {
    fn select(self, repository: &str, space: &str, selected: Option<&str>) -> Result<Entry> {
        ensure!(
            self.record_type == "session" && self.schema_version == 7,
            "Expected a Recall schema 7 session."
        );
        let s = self.session;
        if s.local_only
            || !matches!(s.topology.thread_role.as_deref(), None | Some("primary" | "unknown"))
            || s.repo_remote.as_deref().is_some_and(|r| !r.is_empty() && r != repository)
        {
            return Ok(Entry::Skip);
        }
        ensure!(
            !s.id.trim().is_empty()
                && !s.source.is_empty()
                && s.source
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
            "The session has no valid source identity."
        );
        if let Some(source) = selected {
            ensure!(source == s.source, "Use one exact Recall source ID with --source.");
        } else if has_native_capture(&s.source) {
            return Ok(Entry::Native(s.source));
        }
        let mut turns = self.messages;
        turns.sort_unstable_by_key(|t| t.seq);
        ensure!(
            turns.windows(2).all(|pair| pair[0].seq < pair[1].seq),
            "The session contains duplicate message numbers."
        );
        let messages: Vec<_> = turns
            .into_iter()
            .filter(|t| {
                matches!(t.role.as_str(), "user" | "assistant") && !t.content.trim().is_empty()
            })
            .map(|t| Message {
                role: t.role,
                content: t.content,
                timestamp: t
                    .timestamp
                    .and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok())
                    .map(|date| date.to_string()),
            })
            .collect();
        if messages.is_empty() {
            return Ok(Entry::Skip);
        }
        let identity = serde_json::to_vec(&(space, repository, &s.source, s.id))?;
        let id = format!("recall-{:x}", Sha256::digest(identity));
        let title =
            if s.title.trim().is_empty() { format!("Recall · {}", s.source) } else { s.title };
        Ok(Entry::Import(Thread { id, title, source: s.source, messages }))
    }
}

pub fn has_native_capture(source: &str) -> bool {
    matches!(
        source,
        "amp"
            | "antigravity"
            | "antigravity-cli"
            | "cherry-studio"
            | "claude-code"
            | "codebuddy"
            | "codex"
            | "copilot-cli"
            | "cursor"
            | "deepseek-harness"
            | "devin"
            | "gemini-cli"
            | "grok"
            | "kimi-code"
            | "mimo-code"
            | "muse-code"
            | "omp"
            | "opencode"
            | "openhands"
            | "pi"
            | "zcode"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn session(id: &str) -> Record {
        serde_json::from_value(json!({
            "record_type": "session",
            "schema_version": 7,
            "session": {
                "source": "goose", "source_id": "shared", "id": id,
                "title": "Build", "topology": {"thread_role": null}
            },
            "messages": [{"seq": 0, "role": "user", "content": "Build the project"}]
        }))
        .unwrap()
    }

    #[test]
    fn independent_sessions_with_the_same_native_id_stay_separate() {
        let key = |id, space| {
            let Entry::Import(thread) =
                session(id).select("example.org/team/repo", space, None).unwrap()
            else {
                panic!("Expected an importable session")
            };
            thread.id
        };
        let first = key("one", "work");
        assert_eq!(first, key("one", "work"));
        assert_ne!(first, key("two", "work"));
        assert_ne!(first, key("one", "personal"));
    }

    #[test]
    fn explicit_source_selection_respects_local_only_sessions() {
        let mut record = session("private");
        record.session.local_only = true;
        let result = record.select("example.org/team/repo", "work", Some("goose")).unwrap();
        assert!(matches!(result, Entry::Skip));
    }
}
