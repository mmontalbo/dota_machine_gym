# Addon Manager

Rust helpers for locating a Steam library and installing or removing Dota 2 addons. The crate ships with the bundled `hello_world` Workshop project under `hello_world/` so tooling and assets evolve together.

## Layout

- `src/lib.rs` – `AddonManager` implementation.
- `hello_world/` – Workshop addon that streams telemetry and executes commands.

## Capabilities

- Resolve Steam → Dota 2 → addon directories (with overrides via explicit paths).
- Install or reinstall an addon directory, optionally backing up existing copies.
- List installed addons under `game/dota_addons`.
- Uninstall addons by name.

## Example

```rust
use std::path::Path;
use hello_world_addon_manager::AddonManager;

let manager = AddonManager::new(None)?;
let destination = manager.install(Path::new("addon_manager/hello_world"), None, true)?;
println!("Addon installed at {}", destination.display());
```

Backups are timestamped and stored alongside existing addons. When passing `--steam-path` through `dmctl`, the CLI forwards the explicit root into this crate. The CLI defaults to installing from `addon_manager/hello_world`.
