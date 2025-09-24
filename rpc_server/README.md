# RPC Server

Axum-based bridge that connects the hello_world addon with agents. It stores the latest game state, queues incoming commands, and records event payloads for debugging.

## Running

```bash
# From the workspace root
cargo run -p dota-machine-gym-server
```

Environment variables:

- `RPC_LISTEN_ADDR` – override listen address (default `0.0.0.0:5000`).

## Endpoints

- `POST /state` – addon pushes state snapshots.
- `GET /latest_state` – agents fetch the newest snapshot.
- `POST /command` – agents enqueue commands.
- `GET /commands` – addon drains command queue (limit query param, clamped to 50).
- `POST /event` – addon or agents send lifecycle/status events (last 500 stored).
- `POST /ping` – health probe returning `{"message":"pong"}`.
- `GET /healthz` – readiness probe returning `204`/`200`.
