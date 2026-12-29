"""Writes a page that plays a recording: python examples/replay_page.py OUT.html PART...

It shows the capture zones, the tickets, one guided projectile, and the directions of one tank.
The page is one file, loads nothing and has no player names. Its steps are packets and not
times, so it also works if the clock of the recording goes back.
"""

import json
import sys
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Any

import wrpl

STEPS = 400


def known(lookup: Callable[[wrpl.Moment], Any], when: wrpl.Moment) -> Any:
    """The result of a lookup, or the reason why there is none as text."""
    try:
        return lookup(when)
    except wrpl.UnavailableError as gap:
        return gap.reason


def value(observation: wrpl.Observation[Any] | None) -> Any:
    return None if observation is None else observation.value


def ground(vector: Sequence[float] | None) -> list[float] | None:
    """The horizontal part, `x` and `z`."""
    return None if vector is None else [round(vector[0], 3), round(vector[2], 3)]


def forward(q: tuple[float, float, float, float], axis: str) -> list[float]:
    """The `x` or `z` axis of a body in world axes."""
    x, y, z, w = q
    if axis == "x":
        return [1 - 2 * (y * y + z * z), 2 * (x * z - y * w)]
    return [2 * (x * z + y * w), 1 - 2 * (x * x + y * y)]


def ticket_state(mission: wrpl.Mission, team: int, when: wrpl.Moment) -> int | str | None:
    state = known(lambda when: mission.team_at(team, when), when)
    found: int | str | None = state if isinstance(state, str) else value(state.tickets)
    return found


def zone_state(zone: wrpl.Objective, when: wrpl.Moment) -> dict[str, Any] | str:
    state = known(zone.state_at, when)
    if isinstance(state, str):
        return state
    names = ("owner", "progress", "capturing")
    return {name: value(getattr(state, name)) for name in names}


def tank_state(tank: wrpl.Vehicle, when: wrpl.Moment, now: int | None) -> dict[str, Any]:
    """Each direction from its own record with its age, or why it is not known."""
    state, view, turrets = (known(f, when) for f in (tank.state_at, tank.view_at, tank.turrets_at))
    motion = state.motion if isinstance(state, wrpl.VehicleState) else []
    sample = max(motion, key=lambda sample: sample.at, default=None)

    def entry(direction: list[float] | None, time_ms: int | None) -> dict[str, Any] | None:
        if direction is None:
            return None
        age = None if now is None or time_ms is None else now - time_ms
        return {"direction": direction, "age_ms": age}

    row: dict[str, Any] = {"position": ground(sample.position) if sample else None}
    row["heading"] = (
        entry(forward(sample.orientation, "x"), sample.time_ms) if sample else "no sample"
    )
    if isinstance(view, str):
        row["aim"] = row["camera"] = view
    else:
        row["aim"] = entry(ground(view.value.aim), view.time_ms)
        row["camera"] = entry(forward(view.value.camera, "z"), view.time_ms)
    if isinstance(turrets, str):
        row["turret"] = row["commanded"] = turrets
    else:
        turret = turrets.value.turrets[0]
        row["turret"] = turret and entry(ground(turret.current.direction), turrets.time_ms)
        row["commanded"] = turret and entry(ground(turret.commanded.direction), turrets.time_ms)
    return row


def main(out: str, parts: list[str]) -> None:
    report = wrpl.open(parts).reconstruct(world=True, views=True, turrets=True)
    mission = report.mission
    zones = [z for z in mission.objectives if z.kind == "capture_zone" and z.area]
    missile = max(
        (p for p in report.projectiles if p.guidance), key=lambda p: len(p.samples), default=None
    )
    tanks = [v for v in report.vehicles if v.unit_type == 3 and len(v.turrets)]
    tank = max(tanks, key=lambda v: (len(v.views) > 0, len(v.turrets)), default=None)
    count = report.packet_count
    packets = sorted({count * i // STEPS for i in range(STEPS)} | {count - 1}) if count else []
    moments = [wrpl.Moment(packet) for packet in packets]
    times = [report.world_at(when).time_ms for when in moments]
    data = {
        "steps": packets,
        "time": times,
        "zones": [
            {
                "id": str(zone.id),
                "center": ground(zone.area.center),
                "axes": [ground(axis) for axis in zone.area.half_axes or ()],
                "corners": [ground(corner) for corner in zone.area.corners],
                "states": [zone_state(zone, when) for when in moments],
            }
            for zone in zones
            if zone.area
        ],
        "tickets": {
            team: {
                "states": [ticket_state(mission, team, when) for when in moments],
                # A first value after a missing part does not continue the ones before.
                "changes": [
                    [e.at.index, e.after, e.is_first]
                    for e in mission.events
                    if e.kind == "tickets" and e.team == team
                ],
            }
            for team in (1, 2)
        },
        "missile": missile
        and {
            "name": f"{missile.weapon.trigger_name} {missile.id}",
            "end": missile.end,
            "launch": [missile.created.at.index, ground(missile.created.position)],
            "samples": [[s.at.index, ground(s.position)] for s in missile.samples],
            "explosions": [[e.at.index, ground(e.position)] for e in missile.explosions],
        },
        "tank": tank
        and {
            "name": str(tank.id),
            "states": [tank_state(tank, *at) for at in zip(moments, times, strict=True)],
        },
    }
    # Recorded text cannot end the script.
    text = json.dumps(data, allow_nan=False).replace("<", "\\u003c")
    page = Path(__file__).with_name("replay_page.html").read_text("utf-8")
    Path(out).write_text(page.replace("/*DATA*/", text), "utf-8")
    print(f"{len(zones)} zones, {len(packets)} steps, {len(text) // 1000} KB")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2:])
