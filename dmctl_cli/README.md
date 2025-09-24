# dmctl CLI

Rust command-line tool that supervises the Dota Machine Gym loop. It starts and stops the RPC server, launches the addon through Steam, drains command/state queues, and wraps the reference PPO trainer.

## Building

```bash
cargo build -p dmctl
```

## Running

Use the repo-level `./dmctl` shim or invoke the binary directly:

```bash
# From the workspace root
./dmctl server start
./dmctl client start --addon hello_world
./dmctl agent start --timesteps 10000
```

Set `RPC_LISTEN_ADDR`, `STEAM_PATH`, or `PYTHON_BIN` to adjust defaults. `dmctl logs --follow` tails controller logs, while `dmctl server logs` / `dmctl client logs` stream subsystem output.

The CLI depends on `rpc_client` for HTTP calls and `addon_manager` for Steam addon management. `dmctl client install` defaults to sourcing the bundled addon from `addon_manager/hello_world`.
