# rpc_client

Rust crate that wraps the Dota Machine Gym HTTP endpoints for agents and tooling. It encapsulates `reqwest` configuration with sane defaults and offers helpers to enqueue commands, drain queues, and probe health endpoints.

## Usage

Add the crate to your workspace and build a client:

```rust
use dota_machine_rpc_client::RpcClient;

let client = RpcClient::builder()
    .base_url("http://127.0.0.1:5000")
    .build()?;
let state = client.latest_state().await?;
```

Exposed calls:

- `latest_state()` – retrieve the most recent snapshot.
- `enqueue_command()` / `drain_commands()` – interact with the command queue.
- `healthz()` – probe `/healthz` for readiness.

The builder accepts custom timeouts and user-agent headers; defaults match the CLI expectations.
