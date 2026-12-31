"""Rounds, loading, crew, repairs and fires of one vehicle at a time, and how they went on.

python examples/vehicle_status.py TIME_MS PART...
"""

import sys
from collections.abc import Callable
from typing import TypeVar

import wrpl

T = TypeVar("T")

time_ms = int(sys.argv[1])
report = wrpl.open(sys.argv[2:]).reconstruct(vehicle_states=True)

# The vehicle with the most records of its crew, which only ground vehicles and ships have.
histories = [vehicle.history for vehicle in report.vehicles]
history = max((h for h in histories if h is not None), key=lambda h: len(h.crew), default=None)
if history is None:
    sys.exit("no states were recorded")


def known(name: str, lookup: Callable[[int], wrpl.Span[T]]) -> T | None:
    """The latest value. It can be old, and not known is not the same as none."""
    try:
        span = lookup(time_ms)
    except wrpl.UnavailableError as gap:
        print(f"  {name}: not known ({gap.reason})")
        return None
    print(f"  {name}: recorded {span.age_ms(time_ms)} ms before")
    return span.value


print(f"{report.vehicle(history.id).model} at {time_ms} ms")
for weapon in history.weapons:
    load = known(f"weapon of slot {weapon.turret_slot}", weapon.load_at)
    if load is None:
        continue
    rounds = "without a limit" if load.rounds is None else f"{load.rounds} {load.by_group}"
    print(f"    rounds {rounds}")
    if load.loading is not None:
        left = load.loading.remaining_seconds(time_ms)
        # Neither no time nor one that has passed says that the weapon is ready.
        text = "no time" if left is None else f"{left:.1f} s left" if left else "time over"
        groups = f"group {load.loading.loaded_group}, then {load.loading.next_group}"
        print(f"    {groups}, loading: {text}")
if (crew := known("crew", history.crew_at)) is not None:
    print(f"    {crew.alive} left, positions lost: {[m.is_lost for m in crew.members].count(True)}")
if (repair := known("repair", history.repair_at)) is not None:
    left = repair.remaining_seconds(time_ms)
    print("    none" if left is None else f"    {left:.1f} s left, if it goes on")
if (fire := known("fire", history.fire_at)) is not None:
    print(f"    burning parts: {[part.part for part in fire.parts]}")

print("the whole recording")
for weapon in history.weapons:
    counts = [(load.first.time_ms, load.value.rounds) for load in weapon.loads]
    print(f"  rounds of slot {weapon.turret_slot}: {counts}")
for done in history.repairs:
    start = done.countdown[0].first.time_ms
    end = None if done.end is None else done.end.time_ms
    print(f"  repair from {start} to {end} ms, completed: {done.is_completed}")
for burning in history.fire:
    print(f"  {burning.first.time_ms} ms, burning: {burning.value.is_burning}")
