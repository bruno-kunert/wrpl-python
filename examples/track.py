"""The recorded movement of the vehicle with most samples: python examples/track.py PART..."""

import math
import sys

import wrpl

report = wrpl.open(sys.argv[1:]).reconstruct(world=True)
vehicle = max(report.vehicles, key=lambda vehicle: len(vehicle.track), default=None)
if vehicle is None or not len(vehicle.track):
    sys.exit("no movement was recorded")

track = vehicle.track
print(f"{vehicle.model}: {len(track)} samples{', truncated' if track.is_truncated else ''}")
# A slice makes only the objects that it holds.
for sample in track[:: max(1, len(track) // 10)]:
    speed = math.hypot(*sample.velocity)
    x, y, z = sample.position
    print(f"{sample.time_ms} ms  {x:9.1f} {y:8.1f} {z:9.1f}  {speed:5.1f} m/s  {sample.carrier}")
