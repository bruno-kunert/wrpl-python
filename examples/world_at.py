"""Every vehicle at a time: python examples/world_at.py TIME_MS PART..."""

import sys

import wrpl

time_ms = int(sys.argv[1])
report = wrpl.open(sys.argv[2:]).reconstruct(world=True)

try:
    world = report.world_at(time_ms)
except wrpl.UnavailableError as gap:
    sys.exit(f"the world at {time_ms} ms is not known: {gap.reason}")

if world.scope != "from_start":
    print(f"only what was recorded from part {world.scope_part} on")
for vehicle in world.vehicles:
    model = report.vehicle(vehicle.id).model
    state = vehicle.state.value if vehicle.state is not None else "no state"
    print(f"{vehicle.id!s:12} {model or '?':30} {state}")
    for sample in vehicle.motion:
        x, y, z = sample.position
        age = "?" if sample.time_ms is None else time_ms - sample.time_ms
        print(f"{'':12} at {x:.0f}, {y:.0f}, {z:.0f} m ({sample.frame}), {age} ms old")
