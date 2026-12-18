# recall-nowledge

Import indexed conversations from the current Git repository into local Nowledge Mem.
Each Recall session becomes one thread with user messages and assistant replies in order.
Backfill reads the Recall CLI export. It never opens the Recall database.

## Preview and import

Use Recall 1.1.0-rc.1 or later with export schema 7 and the Nowledge Mem CLI.
The local acceptance run used Recall 1.2.0 and nmem 0.10.128 on Apple Silicon.
Start Nowledge Mem and put both `recall` and `nmem` on your PATH.

Build the extension from this directory. Save the executable path before you change directories.

```sh
cargo build --release --locked
plugin="$PWD/target/release/recall-nowledge"
```

In the project checkout, run the following commands. The checkout needs a network origin.
Skip the sync step if the index already contains the sessions you want.

```sh
recall sync --project .
"$plugin" backfill --time 30d --dry-run
```

The preview reads existing threads and reports planned changes without sending message text.
The server address is `127.0.0.1:14242`. Use `--port` for a different local port.
The destination is the Space with ID `default`. Use `--space work` to select another Space by name or alias.
Backfill overrides the server URL and Space from the environment.

Before you write, confirm the repository, Space, and counts in the preview.
Recall masks detected credentials and replaces known home and project paths.
Other sensitive text can remain. Do not import sessions that you cannot share with the selected Space.

```sh
"$plugin" backfill --time 30d
"$plugin" backfill --time 30d --dry-run
```

Open Threads in Nowledge Mem to inspect the saved conversations.
If the history did not change, the second preview reports zero new messages.
Omit `--time` for all indexed history in this repository. Use `--format json` for machine output.

## Selection and recovery

Backfill skips subagents, empty conversations, other known repositories, and sessions that Recall exports as `local_only`.
A normal `recall import` can lose that flag. Review imported history before backfill.
Removing or retracting a session in Recall does not remove a saved thread in Nowledge Mem.

By default, backfill skips sources with known native capture even if the native plugin is inactive.
The report lists skipped sources. To include only one source, use its exact Recall ID.
If Nowledge Mem already captured the conversation, this creates a separate copy.

```sh
"$plugin" backfill --source codex --space work --dry-run
```

The thread ID depends on the Space ID, repository remote, source, and local Recall session ID.
Use one writer at a time. A different remote, Space, or local session ID creates a separate thread.
Rebuilding the index or switching computers can assign new session IDs and create duplicate threads.
Backfill appends messages only when the saved roles and text match the start of the Recall conversation.
A conflict leaves that thread unchanged. Other threads can still import.
After a failure, preview again before you retry. Earlier writes remain in Nowledge Mem.

Add `--distill` to request memory extraction for new or extended threads.
The configured model can receive the conversation and incur charges.
A successful request does not confirm that the model produced memories.
If the request fails, inspect the saved thread and retry from Nowledge Mem.
A repeat import skips unchanged threads and does not repeat the request.

## Local installation

The official catalog does not list this build. The standalone executable needs no installation.
To use `recall nowledge`, package the binary for this machine and install the archive with Recall.

```sh
tar -czf target/recall-nowledge.tar.gz -C target/release recall-nowledge
recall ext install nowledge --from-archive target/recall-nowledge.tar.gz
recall nowledge backfill --help
```

In Recall 1.2, `recall ext upgrade nowledge` skips this local installation.
To update the extension, build the new version and repeat the packaging and installation steps above.

Use `recall ext remove nowledge` to remove the extension. This keeps the imported threads.
