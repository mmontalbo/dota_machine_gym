import argparse
import time
from pathlib import Path

from stable_baselines3 import PPO
from stable_baselines3.common.callbacks import BaseCallback

from dota_machine_env import DotaMachineEnv


class AgentStatusCallback(BaseCallback):
    """Emit heartbeats and lifecycle events while training."""

    def __init__(self, env: DotaMachineEnv, heartbeat_interval: float = 10.0, verbose: int = 0):
        super().__init__(verbose)
        self._env = env
        self._heartbeat_interval = heartbeat_interval
        self._last_heartbeat = 0.0
        self._start_time = 0.0

    def _on_training_start(self) -> None:
        self._start_time = time.time()
        self._last_heartbeat = self._start_time
        self._env.send_event(
            "agent_status",
            {
                "state": "starting",
                "timestamp": self._start_time,
                "reason": "training_begin",
            },
        )
        print(f"TRAINING_STARTED timestamp={self._start_time:.3f}")

    def _on_step(self) -> bool:
        now = time.time()
        if now - self._last_heartbeat >= self._heartbeat_interval:
            self._env.send_event(
                "agent_heartbeat",
                {
                    "step": self.num_timesteps,
                    "timestamp": now,
                },
            )
            self._last_heartbeat = now
            elapsed = now - self._start_time
            print(f"TRAINING_HEARTBEAT step={self.num_timesteps} elapsed={elapsed:.1f}s")
        return True

    def _on_training_end(self) -> None:
        stop_time = time.time()
        self._env.send_event(
            "agent_status",
            {
                "state": "stopping",
                "step": self.num_timesteps,
                "timestamp": stop_time,
                "reason": "completed",
            },
        )
        print(
            "TRAINING_STOPPED "
            f"steps={self.num_timesteps} elapsed={stop_time - self._start_time:.1f}s "
            f"timestamp={stop_time:.3f}"
        )


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Train a PPO policy against the Dota Machine Gym RPC server")
    parser.add_argument("--server", default="http://127.0.0.1:5000", help="RPC server base URL")
    parser.add_argument("--timesteps", type=int, default=10000, help="Total timesteps to train for")
    parser.add_argument(
        "--checkpoint",
        default="dmg_ppo",
        help="Output path (without extension) for the trained policy checkpoint",
    )
    parser.add_argument(
        "--verbose",
        type=int,
        default=1,
        choices=[0, 1, 2],
        help="Verbosity level passed to Stable Baselines",
    )
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    env = DotaMachineEnv(server_url=args.server)
    model = PPO("MlpPolicy", env, verbose=args.verbose)
    callback = AgentStatusCallback(env, heartbeat_interval=10.0, verbose=args.verbose)
    model.learn(total_timesteps=args.timesteps, callback=callback)
    checkpoint = Path(args.checkpoint).with_suffix("")
    model.save(checkpoint.as_posix())
    env.close()


if __name__ == "__main__":
    main()
