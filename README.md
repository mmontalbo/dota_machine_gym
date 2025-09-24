# Dota Machine Gym

A playground for running reinforcement learning experiments against Dota 2. The RPC server bridges the game client with reinforcement-learning agents, and `dmctl` coordinates the components.

## What’s Included

- `addon_manager/` – Rust addon manager crate plus the bundled `hello_world` Workshop files.
- `addon_manager/hello_world/` – custom addon that publishes game state and executes game actions on behalf of the agent.
- `rpc_server/` – HTTP bridge that shares state, queues commands, and records events.
- `rpc_client/` – reusable Rust client for the RPC endpoints.
- `dota_machine_gym/` – Gymnasium environment and PPO trainer used by the reference agent.
- `dmctl_cli/` + `./dmctl` – supervisor CLI for starting the server, addon, and agent.

Requires Steam + Dota 2 (Workshop Tools enabled) and a Linux shell with Rust 1.74+ and Python 3.11. `nix-shell` or `direnv` will install Python deps and expose `PYTHON_BIN`.

## Quick Start

```bash
# 1. Enter the dev shell
nix-shell   # or: direnv allow

# 2. Start the RPC bridge and follow logs (optional)
./dmctl server start
./dmctl server logs --follow

# 3. Launch the addon through Steam
./dmctl client start --addon hello_world
./dmctl client logs --follow

# 4. Inspect live state/command queues
./dmctl state latest
./dmctl queue drain --limit 5

# 5. Train the bundled PPO agent in the background
./dmctl agent start --timesteps 10000 --checkpoint dmg_ppo
./dmctl agent logs --follow

# 6. Shut everything down when finished
./dmctl agent stop
./dmctl client stop
./dmctl server stop
```
