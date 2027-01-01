"""Inspect recorded client camera history, mode changes, and reference resolution.

Client camera data (0xD043, 0xD045) is available only in client recordings and is
separate from server-only `View` (0xF0CC).

python examples/camera.py PART...
"""

import sys

import wrpl

if len(sys.argv) < 2:
    sys.exit("usage: python examples/camera.py PART...")

recording = wrpl.open(sys.argv[1:])
report = recording.reconstruct(world=True, client_camera=True)
camera = report.client_camera

print(
    f"recording: {'server' if recording.is_server else 'client'}, "
    f"format {recording.format_version:#x}"
)
print(
    f"camera samples={len(camera.samples)}, modes={len(camera.mode_changes)}, "
    f"local_players={len(camera.local_players)}, decode_errors={camera.decode_errors}"
)
if recording.is_server:
    print(
        "note: server recordings carry no client camera poses "
        "(only optional 0xD044 clear sentinels)"
    )

for binding in camera.local_players:
    b = binding.value
    print(
        f"  binding at {binding.time_ms} ms: slot={b.player_slot}, "
        f"unit_index={b.unit_index} (raw={b.raw_player_no}, {b.raw_unit_index})"
    )

for mode in camera.mode_changes[:20]:
    label = "cleared (0xFFFFFFFF)" if mode.value is None else f"slot {mode.value}"
    print(f"  mode at {mode.time_ms} ms: {label}")

# Group consecutive camera poses by reference kind and show safely resolved world positions.
by_kind: dict[str, int] = {}
for obs in camera.samples:
    by_kind[obs.value.reference.kind] = by_kind.get(obs.value.reference.kind, 0) + 1
print("reference breakdown:", by_kind)

for obs in camera.samples[:10]:
    s = obs.value
    fov = "none" if s.fov_degrees is None else f"{s.fov_degrees:.1f} deg (axis unresolved)"
    world_pos: tuple[float, float, float] | None = None
    ref_ep = s.reference_episode
    if isinstance(ref_ep, wrpl.VehicleId):
        try:
            state = report.vehicle(ref_ep).state_at(obs.at)
        except (KeyError, wrpl.UnavailableError):
            state = None
        if state is not None and state.motion:
            world_pos = s.world_position(ref_ep, state.motion[0].position)
    elif isinstance(ref_ep, wrpl.ProjectileId):
        proj_samples = [p for p in report.projectile(ref_ep).samples if p.at.index <= obs.at.index]
        if proj_samples:
            world_pos = s.world_position(ref_ep, proj_samples[-1].position)
    pos_text = (
        "unavailable"
        if world_pos is None
        else f"({world_pos[0]:.1f}, {world_pos[1]:.1f}, {world_pos[2]:.1f})"
    )
    print(
        f"  {obs.time_ms} ms: ref={s.reference.kind} target={s.reference.target} "
        f"mode={s.camera_index} fov={fov} world_pos={pos_text}"
    )
