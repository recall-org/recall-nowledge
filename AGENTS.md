# recall-nowledge

This repository builds the Nowledge Mem extension for Recall.
Core owns indexing, storage, and session export.
Consume core through its CLI JSON and JSONL protocol.
Do not read recall.db or import Recall Rust internals.

## Development

Run these commands before pushing:

```sh
cargo audit --file Cargo.lock
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo run --locked -- --recall-extension-manifest
cargo run --locked -- --help
```

Use cargo-audit 0.22.2.
Keep machine output on stdout and diagnostics on stderr.
Do not add code comments or documentation comments.
Use plain English for tracked content and signed-off commits.

## Releases

Cargo.toml is the version source.
Use immutable v<version> tags and SemVer 2.0.0.
Prereleases use -alpha.N, -beta.N, or -rc.N.
The release workflow builds four targets and publishes checksums with local GITHUB_TOKEN permissions.
After publication, run catalog-sync.yml in recall-org/extensions.
Do not publish a release without explicit owner authorization.
