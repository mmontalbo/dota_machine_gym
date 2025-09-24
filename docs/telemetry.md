# Telemetry Reference

This file describes the payloads exchanged between the hello_world addon, the RPC server, and agent tooling. All endpoints use JSON over HTTP.

## State snapshots (`POST /state`)

The addon streams state at ~360 Hz with the following shape:

```json
{
  "f": 123,           // Frame counter
  "td": 12.345,       // Dota time (GameRules:GetDOTATime)
  "tg": 34.567,       // Game time (GameRules:GetGameTime)
  "h": ["…"],        // Hero batches
  "c": ["…"]         // Creep batches
}
```

The `h` and `c` entries are arrays containing comma-separated numeric batches. They can also be delivered as nested arrays; the server and Python environment normalise both shapes.

### Hero batch (`HERO_FIELD_COUNT = 33`)

Each hero entry encodes 33 fields in order:

| Index | Field | Notes |
|-------|-------|-------|
| 0 | entity_id | `entindex()` |
| 1 | player_id | `GetPlayerID()` |
| 2 | hero_id | `GetHeroID()` |
| 3 | team | `GetTeamNumber()` |
| 4 | alive | 1 if alive, else 0 |
| 5 | hp | `GetHealth()` |
| 6 | hp_max | `GetMaxHealth()` |
| 7 | mana | `GetMana()` |
| 8 | mana_max | `GetMaxMana()` |
| 9 | x | world position X |
| 10 | y | world position Y |
| 11 | z | world position Z |
| 12 | yaw_deg | character yaw in degrees |
| 13 | gold | current gold |
| 14 | xp | accumulated experience |
| 15 | buyback_cooldown | seconds until buyback available |
| 16 | buyback_cost | gold required for buyback |
| 17 | buyback_gold_cap | `GetBuybackGoldLimitTime()` |
| 18 | strength | raw attribute value |
| 19 | agility | raw attribute value |
| 20 | intellect | raw attribute value |
| 21 | primary_attribute | enum from `GetPrimaryAttribute()` |
| 22 | attack_speed | `GetIncreasedAttackSpeed(false)` |
| 23 | base_damage_min | `GetBaseDamageMin()` |
| 24 | base_damage_max | `GetBaseDamageMax()` |
| 25 | armor | `GetPhysicalArmorBaseValue()` |
| 26 | kills | hero kills |
| 27 | deaths | hero deaths |
| 28 | assists | hero assists |
| 29 | last_hits | lane/jungle last hits |
| 30 | denies | denies |
| 31 | respawn_timer | `GetTimeUntilRespawn()` |
| 32 | last_damage_time | `GetMostRecentDamageTime()` |

The reference Python environment focuses on position, health, mana, gold, level, and nearest creeps, but the full payload is available for custom agents.

### Creep batch (`CREEP_FIELD_COUNT = 7`)

Each creep entry encodes 7 fields in order:

| Index | Field | Notes |
|-------|-------|-------|
| 0 | entity_id | `entindex()` |
| 1 | team | `GetTeamNumber()` |
| 2 | hp | `GetHealth()` |
| 3 | hp_max | `GetMaxHealth()` |
| 4 | x | world position X |
| 5 | y | world position Y |
| 6 | z | world position Z |

## Command queue (`GET /commands`, `POST /command`)

Commands are JSON objects that must include an `id`. The hello_world addon understands actions of type `move`, `stop`, and `attack`. Additional fields include:

- `x`, `y`: world offsets or target positions, depending on the action.
- `queue`: optional boolean to match Dota's action queue.
- `target_id`: entity id for targeted attacks.
- `range`: attack range when targeting positions.

The server keeps the most recent 200 commands and drains them FIFO.

## Events (`POST /event`)

Game and trainer components can post structured events to `/event`. The server retains the latest 500 entries to aid debugging and responds with:

```json
{"status": "ok"}
```

The reference PPO trainer emits `agent_status` and `agent_heartbeat` events every ~10 seconds. The addon utilities can also send events such as `hello_world` or `player_connected`.

## Ping (`POST /ping`)

A simple connectivity probe that responds with `{"message": "pong"}`.
