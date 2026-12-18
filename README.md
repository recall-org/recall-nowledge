# recall-nowledge

Import indexed conversations from the current Git repository into local [Nowledge Mem](https://github.com/nowledge-co/nowledge-mem).
Each Recall session becomes one thread with user messages and assistant replies in order.
Backfill reads the Recall CLI export. It never opens the Recall database.

## Install from the Recall catalog

Use Recall 1.1.0-rc.1 or later with export schema 7 and the Nowledge Mem CLI.
The local acceptance run used Recall 1.2.0 and nmem 0.10.128 on Apple Silicon.
Make sure that both `recall` and `nmem` are on your PATH.

```sh
recall ext install nowledge
recall nowledge backfill --help
```

If Recall reports `Cannot replace nowledge`, a different build of the same version is already installed.
Run `recall ext remove nowledge` to remove that build. Then repeat the installation.
Removing the extension keeps your imported threads in Nowledge Mem.

To update a catalog installation, run `recall ext upgrade nowledge`.

## Preview and import

Start Nowledge Mem. Run the following commands in a Git checkout with a network origin.
Skip the sync step if the index already contains the sessions you want.

```sh
recall sync --project .
recall nowledge backfill --time 30d --dry-run
```

The preview reads existing threads and reports planned changes without sending message text.
The server address is `127.0.0.1:14242`. Use `--port` for a different local port.
The destination is the Space with ID `default`. Use `--space work` to select another Space by name or alias.
Backfill overrides the server URL and Space from the environment.

Before you write, confirm the repository, Space, and counts in the preview.
Recall masks detected credentials and replaces known home and project paths.
Other sensitive text can remain. Do not import sessions that you cannot share with the selected Space.

```sh
recall nowledge backfill --time 30d
recall nowledge backfill --time 30d --dry-run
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
recall nowledge backfill --source codex --space work --dry-run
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

## Build from source

On macOS or Linux, build the extension in the `recall-nowledge` checkout.
To run the standalone executable, use `target/release/recall-nowledge` after the build.
To install the local build with Recall, run all four commands.

```sh
cargo build --release --locked
tar -czf target/recall-nowledge.tar.gz -C target/release recall-nowledge
recall ext install nowledge --from-archive target/recall-nowledge.tar.gz
recall nowledge backfill --help
```

In Recall 1.2, `recall ext upgrade nowledge` skips this local installation.
To update it, repeat the steps above with the new version.
