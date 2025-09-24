# hello_world Addon

Custom Dota 2 Workshop Tools addon used by Dota Machine Gym. It streams hero/creep telemetry to the RPC server and executes queued commands.

## Layout

- `scripts/vscripts/addon_game_mode.lua` – main game loop; packs hero/creep data, polls `/commands`, and applies actions.
- `scripts/vscripts/libraries/http_client.lua` – Panorama-compatible HTTP helper that posts to `/state`, `/event`, and `/command`.
- `scripts/vscripts/libraries/logger.lua` – lightweight logger that prefixes output with `[D2MG]` tags.
- `resource/` / `content/` / `maps/` – Panorama UI, localization, and map assets packaged with the addon.

## Launching via CLI

Use the supervisor to install or run the addon through Steam:

```bash
# Install into your Steam library (backs up existing copy)
./dmctl client install --source addon_manager/hello_world

# Launch and follow logs
./dmctl client start --addon hello_world
./dmctl client logs --follow
```
