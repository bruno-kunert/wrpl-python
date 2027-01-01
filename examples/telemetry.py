"""Inspect recorded client aircraft cockpit telemetry and channel availability.

Cockpit telemetry (0xD04A) is available only in client recordings and describes only
the recording player's active aircraft when it has a cockpit. Missing channels return
None and must not be interpreted as zero.

python examples/telemetry.py PART...
"""

import sys

import wrpl

if len(sys.argv) < 2:
    sys.exit("usage: python examples/telemetry.py PART...")

recording = wrpl.open(sys.argv[1:])
report = recording.reconstruct(telemetry=True)
telemetry = report.telemetry

print(
    f"recording: {'server' if recording.is_server else 'client'}, "
    f"format {recording.format_version:#x}"
)
print(
    f"telemetry samples={len(telemetry.samples)}, decode_errors={telemetry.decode_errors}, "
    f"truncated={telemetry.is_truncated}"
)
if not telemetry.samples:
    print(
        "no cockpit telemetry recorded (server recording, ground vehicle, or cockpit-less vehicle)"
    )
    sys.exit(0)

observed = sorted(telemetry.observed_channels())
classified = [(idx, wrpl.TelemetryChannel.from_index(idx)) for idx in observed]
named = [
    f"{idx}:{ch.kind}" + (f"[{ch.slot}]" if ch.slot is not None else "")
    for idx, ch in classified
    if ch is not None
]
raw_only = [idx for idx, ch in classified if ch is None]
print(
    f"observed channels ({len(observed)} total; absence does not distinguish unmounted vs <= 1e-5):"
)
print("  confirmed:", ", ".join(named[:20]) + (" ..." if len(named) > 20 else ""))
if raw_only:
    print("  unclassified raw IDs:", raw_only[:20])

# Per-vehicle summary (each VehicleId separates respawns / reused entity IDs).
seen_vehicles: list[wrpl.VehicleId] = []
for obs in telemetry.samples:
    vid = obs.value.vehicle
    if vid is not None and vid not in seen_vehicles:
        seen_vehicles.append(vid)

for vid in seen_vehicles:
    model = report.vehicle(vid).model
    per_vehicle = telemetry.for_vehicle(vid)
    channels = telemetry.observed_channels_for_vehicle(vid)
    print(f"vehicle {vid} ({model}): {len(per_vehicle)} samples, {len(channels)} observed channels")
    first = per_vehicle[0]
    s = first.value
    print(
        f"  first at {first.time_ms} ms: IAS={s.ias_mps} m/s, Mach={s.mach}, "
        f"cockpit_alt={s.cockpit_altimeter}, normal_g={s.normal_g}, "
        f"AoA={s.aoa_degrees} deg, throttle0={s.throttle(0)}, rpm0={s.rpm(0)}, "
        f"gear={s.gear}, flaps={s.flaps}"
    )
