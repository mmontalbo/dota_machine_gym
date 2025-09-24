# dota_machine_gym

Python tooling that mirrors the live Dota Machine Gym loop. It contains a Gymnasium environment backed by the RPC server and a Stable-Baselines3 PPO trainer used by `dmctl agent`.

## Requirements

Install dependencies inside the repo-provisioned virtual environment or manually:

```bash
python -m venv .venv
source .venv/bin/activate
pip install -r requirements.txt
```

`nix-shell` / `direnv allow` handle these steps automatically and also expose `PYTHON_BIN` for the CLI.

## Usage

- `dota_machine_env.py` – contains `DotaMachineEnv`, which polls `/latest_state`, queues commands via `/command`, and reports events.
- `train.py` – trains a PPO policy and emits heartbeats/events every ~10 seconds.

Run training manually if you prefer not to use the CLI:

```bash
python train.py --server http://127.0.0.1:5000 --timesteps 10000 --checkpoint dmg_ppo
```

The environment keeps the most recent observation and auto-selects a nearby creep as the default attack target. Extend reward shaping or action space inside `dota_machine_env.py`.
