import gymnasium as gym
import numpy as np
from gymnasium import spaces
import requests
import json
import time
import math


HERO_FIELD_COUNT = 33
CREEP_FIELD_COUNT = 7


def _convert_to_float_list(values, expected_length):
    try:
        return [float(values[index]) for index in range(expected_length)]
    except (TypeError, ValueError, IndexError):
        return None


def _normalize_batches(payload, expected_length):
    if payload is None:
        return []

    batches = []

    if isinstance(payload, str):
        parts = payload.split(",")
        converted = _convert_to_float_list(parts, expected_length)
        if converted:
            batches.append(converted)
        return batches

    if isinstance(payload, (list, tuple)):
        if not payload:
            return []

        first = payload[0]

        if isinstance(first, str):
            for entry in payload:
                if isinstance(entry, str):
                    parts = entry.split(",")
                    converted = _convert_to_float_list(parts, expected_length)
                    if converted:
                        batches.append(converted)
            return batches

        if isinstance(first, (list, tuple)):
            for entry in payload:
                converted = _convert_to_float_list(entry, expected_length)
                if converted:
                    batches.append(converted)
            return batches

        if all(isinstance(item, (int, float)) for item in payload):
            for start in range(0, len(payload), expected_length):
                chunk = payload[start : start + expected_length]
                if len(chunk) == expected_length:
                    converted = _convert_to_float_list(chunk, expected_length)
                    if converted:
                        batches.append(converted)
            return batches

        chunk = []
        for item in payload:
            chunk.append(item)
            if len(chunk) == expected_length:
                converted = _convert_to_float_list(chunk, expected_length)
                if converted:
                    batches.append(converted)
                chunk = []
        return batches

    return []


class DotaMachineEnv(gym.Env):
    def __init__(self, server_url="http://localhost:5000", request_timeout=0.2):
        super().__init__()
        self.server_url = server_url.rstrip("/")
        self.command_endpoint = f"{self.server_url}/command"
        self.state_endpoint = f"{self.server_url}/latest_state"
        self.event_endpoint = f"{self.server_url}/event"
        self.session = requests.Session()
        self.request_timeout = request_timeout
        self.command_id = 0
        
        # Observation: [hero_x, hero_y, hero_hp, hero_mana, hero_gold, hero_level, creep_hp, creep_x, creep_y]
        self.observation_space = spaces.Box(
            low=np.array([-8000, -8000, 0, 0, 0, 1, 0, -8000, -8000]),
            high=np.array([8000, 8000, 3000, 2000, 99999, 30, 3000, 8000, 8000]),
            dtype=np.float32
        )
        self.last_observation = np.zeros(9, dtype=np.float32)
        self.current_target_id = None
        self.current_target_position = None
        
        # Actions: 8 directions + stop + attack
        self.action_space = spaces.Discrete(10)
        
    def reset(self, seed=None, options=None):
        super().reset(seed=seed)
        obs = self._get_observation()
        self.last_observation = obs
        return obs, {}
    
    def step(self, action):
        # Create command with ID for Dota to track
        self.command_id += 1
        
        # Map action to movement
        movements = [
            (0, 1000),      # North
            (707, 707),     # NE  
            (1000, 0),      # East
            (707, -707),    # SE
            (0, -1000),     # South
            (-707, -707),   # SW
            (-1000, 0),     # West
            (-707, 707),    # NW
        ]
        
        if action < 8:
            dx, dy = movements[action]
            cmd = {"id": self.command_id, "type": "move", "x": dx, "y": dy}
        elif action == 8:
            cmd = {"id": self.command_id, "type": "stop"}
        else:
            cmd = {"id": self.command_id, "type": "attack"}
            if self.current_target_id is not None:
                cmd["target_id"] = int(self.current_target_id)
                cmd["range"] = 800
            elif self.current_target_position is not None:
                tx, ty = self.current_target_position
                cmd["x"] = float(tx)
                cmd["y"] = float(ty)
            else:
                cmd["x"] = float(self.last_observation[0])
                cmd["y"] = float(self.last_observation[1])
        
        # Send command to server
        try:
            self.session.post(
                self.command_endpoint,
                json=cmd,
                timeout=self.request_timeout,
            )
        except requests.RequestException as e:
            print(f"Failed to send command: {e}")

        # Small delay to respect desired command rate (~4 Hz)
        time.sleep(0.25)

        # Get new observation
        obs = self._get_observation()
        self.last_observation = obs
        
        # Calculate reward (customize this for your task)
        reward = self._calculate_reward(obs)
        
        # Episode never ends (continuous play)
        terminated = False
        truncated = False
        
        return obs, reward, terminated, truncated, {}

    def send_event(self, event_type: str, payload: dict | None = None) -> None:
        body = {
            "event_type": event_type,
            "timestamp": time.time(),
        }
        if payload:
            body.update(payload)

        try:
            self.session.post(
                self.event_endpoint,
                json=body,
                timeout=self.request_timeout,
            )
        except requests.RequestException as exc:
            print(f"Failed to send event '{event_type}': {exc}")

    def close(self):
        try:
            self.session.close()
        finally:
            super().close()

    def _get_observation(self):
        try:
            response = self.session.get(
                self.state_endpoint,
                timeout=self.request_timeout,
            )
            response.raise_for_status()
            state_json = response.text

            state = json.loads(state_json)

            if isinstance(state, dict):
                heroes = _normalize_batches(state.get("h"), HERO_FIELD_COUNT)
                if heroes:
                    hero_values = heroes[0]
                    x = hero_values[9]
                    y = hero_values[10]
                    hp = hero_values[5]
                    mana = hero_values[7]
                    gold = hero_values[13]
                    xp = hero_values[14]
                    level = min(30, 1 + int(xp / 200))

                    creep_hp = 0.0
                    creep_x = 0.0
                    creep_y = 0.0
                    self.current_target_id = None
                    self.current_target_position = None

                    creeps = _normalize_batches(state.get("c"), CREEP_FIELD_COUNT)
                    if creeps:
                        nearest_dist = None
                        nearest = None
                        for creep_values in creeps:
                            creep_id = int(creep_values[0])
                            creep_hp_val = creep_values[2]
                            creep_x_val = creep_values[4]
                            creep_y_val = creep_values[5]

                            dist = math.hypot(creep_x_val - x, creep_y_val - y)
                            if nearest_dist is None or dist < nearest_dist:
                                nearest_dist = dist
                                nearest = (creep_id, creep_hp_val, creep_x_val, creep_y_val)

                        if nearest is not None:
                            self.current_target_id = int(nearest[0])
                            creep_hp = float(nearest[1])
                            creep_x = float(nearest[2])
                            creep_y = float(nearest[3])
                            self.current_target_position = (creep_x, creep_y)

                    return np.array([x, y, hp, mana, gold, level, creep_hp, creep_x, creep_y], dtype=np.float32)
            
        except requests.RequestException:
            pass
        except json.JSONDecodeError:
            pass

        self.current_target_id = None
        self.current_target_position = None
        return np.zeros(9, dtype=np.float32)
    
    def _calculate_reward(self, obs):
        # Example rewards - customize for your objective
        x, y, hp, mana, gold, level, *_ = obs
        
        # Reward for staying alive
        if hp > 0:
            reward = 0.01
        else:
            reward = -1.0
        
        # Bonus for gold/XP gain (you'd track deltas)
        # reward += (gold_delta * 0.001)
        
        return reward

if __name__ == "__main__":
    # Test the environment
    env = DotaMachineEnv()
    obs, _ = env.reset()
    print(f"Initial observation: {obs}")
    
    print("\nTesting agent control of hero...")
    for i in range(30):
        action = env.action_space.sample()
        obs, reward, terminated, truncated, info = env.step(action)
        print(f"Step {i}: action={action}, pos=({obs[0]:.0f}, {obs[1]:.0f}), hp={obs[2]:.0f}")
        time.sleep(0.1)
