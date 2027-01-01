# wrpl for Python

Python bindings for reading War Thunder replays (WRPL): players, vehicles, world states, movement, gameplay events, statistics, missions, projectiles, turret angles, server camera and aim, recorded rounds, crew, repairs and fires, and client-recording camera and aircraft cockpit telemetry.

The package is a layer over two Rust libraries, which do all decoding and reconstruction:

- [wrpl](https://github.com/bruno-kunert/wrpl) 0.3.0 parses the format.
- [wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct) 0.6.0 follows entities, players and states over time.

It reads client recordings and multipart server recordings of the formats `0x18C2D` and `0x18C37`. It offers the results of the reconstruction, not every message of the format.

This is an early release. Names can still change in a minor release before 1.0.

## Installation

```
pip install wrpl
```

There are wheels for CPython 3.11 and later on x86_64, for Windows and for Linux with glibc 2.28 or later. They need no other package and no Rust. The [releases](https://github.com/bruno-kunert/wrpl-python/releases) have the same files. Elsewhere pip builds from source, which needs Rust 1.89 or later and Git.

From the repository:

```
pip install git+https://github.com/bruno-kunert/wrpl-python@v0.4.0
```

macOS, ARM, musl, PyPy and free-threaded Python are not tested, and there are no wheels for them.

## Quickstart

```python
import wrpl

recording = wrpl.open(["0000.wrpl", "0001.wrpl"])  # all parts, in any order
report = recording.reconstruct(world=True, views=True)

print(recording.level, recording.game_version, "winner:", report.outcome.winner)
for player in report.players:
    print(player.id, player.team, player.statistics)
for vehicle in report.vehicles:
    print(vehicle.id, vehicle.model, vehicle.owner_slot)
```

A synthetic recording to try it is in [tests/data/demo](https://github.com/bruno-kunert/wrpl-python/tree/main/tests/data/demo).

`reconstruct` reads the recording once and keeps what is asked for:

| Argument | Gives |
|---|---|
| `timeline=True` (default) | `players`, `events`, `outcome`, `mission`, `projectiles`, `Player.history`, statistics, bot flags |
| `world=True` | `Vehicle.track`, `Vehicle.state_at`, `world_at`, `resolve` |
| `views=True` | Server camera and aim (`0xF0CC`): `Vehicle.views`, `view_at`. Only server recordings have any |
| `turrets=True` | Turret angles of ground vehicles and ships: `Vehicle.turrets`, `turrets_at`. They cost [memory and time](https://github.com/bruno-kunert/wrpl-python#memory-and-speed), above all for ships |
| `vehicle_states=True` | Rounds, loading, repairs, replenishment, crew, healing, fires, extinguishers and stowages: `Vehicle.history` |
| `client_camera=True` | Client camera poses, mode changes and local-player bindings: `Report.client_camera`, `client_camera_at`. Client recordings only |
| `telemetry=True` | Aircraft cockpit telemetry of the recording player's aircraft: `Report.telemetry`, `telemetry_at`. Client recordings only |
| `names=True`, `chat=True` | Recorded player names and chat text, which are personal data |
| `seek_part=N` | Starts at a server's seek snapshot. The report is partial |
| `limits=wrpl.Limits(...)` | Other limits than the defaults |

`vehicles`, `results`, `final_world()` and the state of the recording are always there.

### World, camera and aim at a time

```python
when = report.resolve(60_000)  # ms of the packet clock, as one packet for several lookups

for vehicle in report.world_at(when).vehicles:
    print(vehicle.id, vehicle.state, vehicle.motion)

for player in report.players:
    try:
        view = player.view_at(when)
    except wrpl.UnavailableError as gap:
        print(player.id, "aim not known:", gap.reason)
    else:
        print(player.id, view.value.aim, view.value.camera, view.age_ms(60_000), "ms old")
```

Lookups take a time in ms, a `Packet` such as `event.at`, or a `Moment`. `resolve` takes only a time.

The packet clock can go back. A time in one of the ranges of `Report.regressed_times` names no state, so every lookup by it raises `UnavailableError`. A packet always names one. After `Report.highest_ms`, `resolve`, the world, vehicle states, client camera and aircraft telemetry raise it too, while the other lookups [give the last value](https://github.com/bruno-kunert/wrpl-python/blob/main/docs/design.md#lookups-by-time).

### Movement and gameplay events

```python
for sample in report.vehicles[0].track[:10]:
    print(sample.time_ms, sample.position, sample.velocity, sample.carrier)

for entry in report.players[0].history:
    match entry.event.detail:
        case wrpl.Kill(victim=victim) if entry.kind == "kill_credited":
            print(entry.time_ms, "kill", victim)
        case wrpl.Hit(detail=wrpl.HitDetail(flight=flight)) if entry.repeat_of is None:
            print(entry.time_ms, entry.kind, flight.distance_from_launch, "m from the launch")
```

`report.events` has the events of the whole recording. Some messages are recorded twice. Skip those whose `repeat_of` is not `None` when you count.

### Mission and projectiles

```python
mission = report.mission
print([(change.time_ms, change.value) for change in mission.tickets(1)])
for objective in mission.objectives:
    if objective.kind == "capture_zone" and objective.area is not None:
        state = objective.state_at(when)
        print(
            objective.id, objective.area.center, "owner:", state.owner, "progress:", state.progress
        )
for capture in mission.captures:
    print(capture.at.time_ms, capture.zone, "to team", capture.team, "by", capture.credited)

for projectile in report.projectiles:
    if projectile.guidance is not None:
        print(projectile.weapon.trigger_name, "from", projectile.launcher.vehicle, projectile.end)
        for sample in projectile.samples[:3]:
            print(sample.time_ms, sample.position, sample.velocity)
```

An owner that was recorded as neutral is an `Observation` with the value `None`. `owner` itself is `None` if nothing was recorded. If `projectile.launcher.owner_slot` is 0 or more, the player who launched the projectile is `report.player_at(projectile.launcher.owner_slot, projectile.created.at)`.

### Turrets

```python
for vehicle in recording.reconstruct(turrets=True).vehicles:
    for state in vehicle.turrets[:1]:
        for turret in filter(None, state.value.turrets):
            print(vehicle.id, turret.slot, turret.current.yaw_degrees, turret.commanded.yaw_degrees)
```

`current` is where a turret points, in steps of 1.42°, and `commanded` where it is being driven to. Neither is the aim of the player, which is `View.aim`. Both are relative to the mount of the turret. `direction` gives them in world axes for slot 0 of tanks, whose mount is the hull. For other turrets it is `None`, because the recording does not tell the mount.

### Rounds, crew, repairs and fires

```python
time_ms = 60_000
for vehicle in recording.reconstruct(vehicle_states=True).vehicles:
    history = vehicle.history
    if history is None:
        continue  # nothing was recorded for this vehicle
    for weapon in history.weapons:
        for load in weapon.loads:
            print(vehicle.id, load.first.time_ms, load.value.rounds, load.value.by_group)
    try:
        crew = history.crew_at(time_ms)
    except wrpl.UnavailableError as gap:
        print(vehicle.id, "crew not known:", gap.reason)
    else:
        print(vehicle.id, crew.value.alive, "left,", crew.age_ms(time_ms), "ms old")
    for repair in history.repairs:
        print(vehicle.id, repair.countdown[0].first.time_ms, repair.is_completed)
```

A `Span` is a value with the first and the last packet that recorded it. The value of a lookup is the latest recorded one, not necessarily the present one, so look at its `age_ms`. The death of a vehicle clears nothing. `Vehicle.id` tells vehicles apart that used the same entity number. [What is not known](#what-is-not-known) has the limits of the meaning.

In client recordings, rounds of tanks and ships are recorded for the recorder's vehicle only. Those of aircraft are without groups there, because the recorded ones are out of date. Loading is not recorded for aircraft, and crew, repairs, fires and the rest only for ground vehicles and ships.

### Client camera and aircraft cockpit telemetry

Client recordings (not server recordings) contain the recording player's camera stream and, while flying an aircraft with a cockpit, sparse cockpit instrument telemetry:

```python
client_report = recording.reconstruct(world=True, client_camera=True, telemetry=True)
camera = client_report.client_camera
telemetry = client_report.telemetry
print("client camera samples:", len(camera.samples), "telemetry samples:", len(telemetry.samples))
if camera.samples:
    sample = camera.samples[0].value
    print("camera ref:", sample.reference.kind, "fov:", sample.fov_degrees)
if telemetry.samples:
    cockpit = telemetry.samples[0].value
    print("IAS m/s:", cockpit.ias_mps, "throttle:", cockpit.throttle(0))
```

Client camera (`client_camera=True`) is a separate data source from server-only `View` (`views=True`). `CameraSample.world_position(reference_episode, reference_position)` returns `None` whenever the reference is dead (`hero_non_alive`), unresolved (`attached_unresolved`), unavailable, or mismatched. Attached references return `VehicleId` for known vehicles, `ProjectileId` for retained projectiles (`timeline=True` and not truncated), and generic `EpisodeId` when the entity's kind cannot be established reliably (never exposing an attached projectile as a `VehicleId`).

Cockpit telemetry (`telemetry=True`) describes only the recording player's active aircraft when it has a cockpit (never other aircraft, ground vehicles, or cockpit-less vehicles). Available channels depend on cockpit instrumentation, missing channels return `None` and must not be interpreted as zero, and recorded cockpit instruments remain distinct from derived `MotionSample` vehicle movement.

The [examples](https://github.com/bruno-kunert/wrpl-python/tree/main/examples) are complete programs. From a checkout:

```
python examples/summary.py tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/world_at.py 60000 tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/track.py tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/timeline.py 0 tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/aim.py 60000 tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/vehicle_status.py 8000 tests/data/states/0000.wrpl
python examples/camera.py tests/data/client_flight/0000.wrpl
python examples/telemetry.py tests/data/client_flight/0000.wrpl
python examples/flight_report.py flight.html
python examples/plot_tracks.py tracks.png tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/replay_page.py replay.html tests/data/combat/0000.wrpl tests/data/combat/0003.wrpl
```

`plot_tracks.py` needs `matplotlib`. `flight_report.py` writes a self-contained SVG flight telemetry page from synthetic data (or from client recordings passed after the output path). `replay_page.py` writes a page to play zones, tickets, a missile and a turret in a browser, without a network. The docstrings describe each class: `help(wrpl.Player)`.

## What is not known

A recording does not tell everything, and a report does not hold what was not asked for. Neither is ever 0, `False` or empty:

- A field that was not recorded is `None`. Where there can be several reasons, a field such as `gap` or `current_gap` beside it has the one that applies.
- A lookup at a moment raises `UnavailableError` with a `reason`. The [names](https://github.com/bruno-kunert/wrpl-python/blob/main/docs/names.md) of all gaps and states are listed.
- What needs another argument of `reconstruct` raises `NotRequestedError`. Inside events and result rows it is `None` instead.
- An `Observation` holds a value with its packet, and a `Span` one with its first and last packet. They have no truth value, because a recorded `False` would count as true. Use `.value`.
- `Player.vehicle_at` and `Vehicle.state_at` give `None` if no vehicle is established or known to be there. After a missing part or a seek entry there can still be one, and the library does not tell the two cases apart.
- `Report.truncated` names what a limit cut. The sequences also have `is_truncated`.
- `Report.issues` counts what did not decode or resolve.
- `Report.reached_end` is false if a part is missing, except a seek snapshot. `part_gaps` and `stop_reason` say where.

Limits of what the values mean:

- Nothing is interpolated.
- Server `View` (`views=True`, `0xF0CC`) exists only in server recordings and is what the client sent, not what the player saw. It is a separate data source from client camera (`client_camera=True`).
- Client camera (`0xD043`, `0xD045`) and aircraft cockpit telemetry (`0xD04A`) are available only in client recordings (server recordings can emit `0xD044` only with the `0xFFFFFFFF` clear sentinel, recorded as `None` in `ClientCamera.mode_changes`). Whether `CameraSample.fov_degrees` is horizontal, vertical or aspect-normalized FOV is unresolved.
- Cockpit telemetry describes only the recording player's active aircraft when it has a cockpit (never other aircraft in the battle, ground vehicles, or cockpit-less vehicles). Available channels depend on cockpit instrumentation (glass-cockpit aircraft can omit analog flight gauges). Missing channels are ambiguous between unmounted and `|value| <= 1e-5` and must not be interpreted as zero. Recorded cockpit telemetry remains distinct from derived `MotionSample` movement (`cockpit_altimeter` uses cockpit-calibrated metres or feet plus an unrecorded map datum; `MotionSample.velocity` is world speed, not true airspeed; `MotionSample.position[1]` is world Y elevation, not confirmed MSL altitude).
- The bot flag belongs to a time and not to an account.
- A hit does not record the exact place or velocity of the impact.
- Why tickets changed, whether a zone is contested and who was in it without a credit are not recorded.
- Rounds of guns, unguided rockets, bombs and torpedoes have no trajectory. The target of a missile is an estimated place, never a vehicle.
- No message links a kill to a hit or a projectile.
- Rounds: the recording names neither weapons nor ammunition and has no capacity. Not every loss of a round is a shot. `ready_seconds` of `None` or in the past does not say that the weapon is ready.
- Crew: the roles of the positions are not recorded. `CrewMember.regenerating_flag` is a recorded flag that is often out of date. `VehicleHistory.regenerating` is the state.
- Repairs, fires, extinguishing: who or what caused, requested or stopped them is not recorded. A fire can end by itself.
- Countdowns: `is_completed` and `Replenishment.ends` say how they ended, or `None` if the records do not tell.
- Stowages: which places are a ready rack, where they are and how much they hold is not recorded. That a timer belongs to a transfer between two places is likely, but not proven.
- Shots, launch messages and sensor targets, which wrpl-reconstruct has, are not offered yet.
- The statistic `kills` counts aircraft only, `ground_kills` and `naval_kills` the others.

The [documentation of wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct/tree/v0.6.0/docs) says what each value means and how it was checked.

## Errors

| Exception | Reason |
|---|---|
| `FileNotFoundError`, other `OSError` | A file cannot be read. The message has the position of the input or the part, not the path |
| `InvalidRecordingError` | Damaged data, no WRPL file, or parts of different recordings |
| `TruncatedRecordingError` | A file that was cut off. A kind of `InvalidRecordingError` |
| `UnsupportedFormatError` | A format or variant that the library does not decode |
| `LimitError` | More live entities than `Limits.entities`, or data beyond a limit of the parser |
| `ValueError`, `TypeError`, `OverflowError` | Wrong arguments |

These end without a report. Missing parts do not: they give an incomplete report that says so.

## Privacy

Player names and chat need a request. Account IDs, the session ID, the recording header's wall-clock timestamp and file paths are not available at all. When `telemetry=True` is enabled on a client recording, analog cockpit clock channels (`TelemetryChannel.HOST_CLOCK_*`) preserve the recorded 12-hour local time of day from the recorder's host.

## Memory and speed

A report stays in Rust. `players`, `events`, `history`, `track`, `views`, `turrets`, `projectiles`, `samples`, `mode_changes`, `local_players`, and `objectives`, `events` and `tickets` of a mission and the lists of `Vehicle.history` are sequences that make an object when it is read, so loops and slices cost only what they use. Each object keeps the whole report alive, except the values: samples, observations, spans, mission events, identities and event details.

The limits hold for the lists in Rust, 1 GiB together by default. They are no limit on the process, and Python objects that you keep come on top, about 170 bytes for a `MotionSample` in a list.

Best of 5 runs with `world=True, views=True` on the largest of 127 recordings that were used for tests, a naval server recording of 24 parts and 61 MB. The Rust column is the same work with wrpl-reconstruct alone. Python 3.13 on Linux, Ryzen 5 3600X, with other programs running:

| Work | Python | Rust |
|---|---|---|
| Open and reconstruct | 4.0 s | 4.0 s |
| Peak memory of the process | 150 MiB | 136 MiB |
| World at 200 times | 23 ms | 20 ms |
| Time and position of 723,634 motion samples | 193 ms | 14 ms |
| Time and kind of 27,928 events | 7.8 ms | 0.4 ms |

`turrets=True` is off by default because of its cost. In one run each, the same recording then took 5.8 s and 473 MiB, because its ships have 24 million recorded turret slots. A tank battle took 0.9 s and 119 MiB instead of 0.7 s and 73 MiB. Views and turret slots share `Limits.views`.

`vehicle_states=True` costs mostly time, and most for ships. Medians of 7 runs with the default options, on the same machine. The library alone needs the same additional time:

| Recording | Without | With vehicle states | Values |
|---|---|---|---|
| Client, ground, 3 MB | 0.11 s, 25 MiB | 0.12 s, 25 MiB | 3,425 |
| Server, ground, 13 MB | 0.53 s, 27 MiB | 0.63 s, 28 MiB | 6,289 |
| Server, air, 6 MB | 0.12 s, 28 MiB | 0.15 s, 28 MiB | 3,624 |
| Server, naval, 59 MB | 3.3 s, 39 MiB | 5.3 s, 52 MiB | 45,908 |

Reading all values of the naval recording once takes 19 ms, and a lookup takes about 1 µs.

`client_camera=True, telemetry=True` adds little overhead on real client recordings (and none on server recordings): on a 22,371-camera / 3,732-telemetry Air RB client recording on the same machine, reconstruction rose from 200 ms / 49 MiB RSS to 212 ms / 54 MiB RSS (+5.2 MiB retained), iterating all 26,103 samples took 4.4 ms, and single lookups took 2–17 µs.

Other threads run during `open`, `reconstruct` and `world_at`, and reports can be shared between threads. A reconstruction cannot be interrupted with Ctrl+C before it ends.

[CONTRIBUTING.md](https://github.com/bruno-kunert/wrpl-python/blob/main/CONTRIBUTING.md) has the checks, and [docs/design.md](https://github.com/bruno-kunert/wrpl-python/blob/main/docs/design.md) explains how the package is built.

## License

MIT or Apache-2.0, at your choice. The [third-party notices](https://github.com/bruno-kunert/wrpl-python/blob/main/THIRD-PARTY-NOTICES.md) list what the wheels link.

War Thunder and Gaijin are names of their respective rights holders and appear only to identify the format. The project is not affiliated with them.
