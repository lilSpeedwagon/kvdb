# Key Value Database

A simple key-value database based on LSM trees (Redis clone). This is a study project.

## Local Development

### Prerequisites

- `cargo`

### Commands

Build the project with all libs and binaries:

```shell
cargo build
```

Build a specific binary (e.g. server):

```shell
cargo build --bin server
```

Build and run server CLI:

```shell
cargo run --bin server -- <args>
```

Build and run client CLI:

```shell
cargo run --bin client -- <args>
```

## Testing

Run all unit tests with:

```shell
cargo test
```
