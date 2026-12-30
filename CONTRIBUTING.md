# Contributing

Use short feature branches and focused pull requests against main. Include
a reproducible fixture for behavior changes and document compatibility
effects. Supply rights information for new assets and dependencies.

```sh
cargo fmt --all --check
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked --release
```

Public licensing of original project code and RFC text is pending review.
