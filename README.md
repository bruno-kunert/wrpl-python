# wrpl for Python

Python bindings for reading War Thunder replays (WRPL): players, vehicles, world states, movement, gameplay events, statistics, and recorded camera and aim.

The package is a layer over two Rust libraries, which do all decoding and reconstruction:

- [wrpl](https://github.com/bruno-kunert/wrpl) 0.2.2 parses the format.
- [wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct) 0.3.0 follows entities, players and states over time.

It reads client recordings and multipart server recordings of the formats `0x18C2D` and `0x18C37`. It offers the results of the reconstruction, not every message of the format.

This is an early release. Names can still change in a minor release before 1.0.

## Installation

The [releases](https://github.com/bruno-kunert/wrpl-python/releases) have wheels for CPython 3.11 and later on x86_64, for Windows and for Linux with glibc 2.28 or later. A wheel needs no other package, no Rust and no network:

```
pip install wrpl-0.1.0-cp311-abi3-win_amd64.whl
pip install wrpl-0.1.0-cp311-abi3-manylinux_2_28_x86_64.whl
```

From source, with Rust 1.89 or later and Git:

```
pip install git+https://github.com/bruno-kunert/wrpl-python@v0.1.0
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
| `timeline=True` (default) | `players`, `events`, `outcome`, `Player.history`, statistics, bot flags |
| `world=True` | `Vehicle.track`, `Vehicle.state_at`, `world_at`, `resolve` |
| `views=True` | Camera and aim: `Vehicle.views`, `view_at`. Only server recordings have any |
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

Lookups take a time in ms, a `Packet` such as `event.at`, or a `Moment`. `resolve` takes only a time. If the packet clock goes back, only a packet names one state.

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

The [examples](https://github.com/bruno-kunert/wrpl-python/tree/main/examples) are complete programs. From a checkout:

```
python examples/summary.py tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/world_at.py 60000 tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/track.py tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/timeline.py 0 tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/aim.py 60000 tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
python examples/plot_tracks.py tracks.png tests/data/demo/0000.wrpl tests/data/demo/0001.wrpl
```

The last one needs `matplotlib`. The docstrings describe each class: `help(wrpl.Player)`.

## What is not known

A recording does not tell everything, and a report does not hold what was not asked for. Neither is ever 0, `False` or empty:

- A field that was not recorded is `None`. Where there can be several reasons, a field such as `gap` or `current_gap` beside it has the one that applies.
- A lookup at a moment raises `UnavailableError` with a `reason`. The [names](https://github.com/bruno-kunert/wrpl-python/blob/main/docs/names.md) of all gaps and states are listed.
- What needs another argument of `reconstruct` raises `NotRequestedError`. Inside events and result rows it is `None` instead.
- An `Observation` holds a value with its packet. It has no truth value, because an observed `False` would count as true. Use `.value`.
- `Player.vehicle_at` and `Vehicle.state_at` give `None` if no vehicle is established or known to be there. After a missing part or a seek entry there can still be one, and the library does not tell the two cases apart.
- `Report.truncated` names what a limit cut. The sequences also have `is_truncated`.
- `Report.issues` counts what did not decode or resolve.
- `Report.reached_end` is false if a part is missing, except a seek snapshot. `part_gaps` and `stop_reason` say where.

Limits of what the values mean:

- Nothing is interpolated.
- The recorded camera and aim are not what the player saw.
- The bot flag belongs to a time and not to an account.
- A hit does not record the exact place or velocity of the impact.
- The statistic `kills` counts aircraft only, `ground_kills` and `naval_kills` the others.

The [documentation of wrpl-reconstruct](https://github.com/bruno-kunert/wrpl-reconstruct/tree/v0.3.0/docs) says what each value means and how it was checked.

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

Player names and chat need a request. Account IDs, the session ID, the wall clock and file paths are not available at all.

## Memory and speed

A report stays in Rust. `players`, `events`, `history`, `track` and `views` are sequences that make an object when it is read, so loops and slices cost only what they use. Each object keeps the whole report alive, except the values: samples, observations, identities and event details.

The limits hold for the lists in Rust, 1 GiB together by default. They are no limit on the process, and Python objects that you keep come on top, about 170 bytes for a `MotionSample` in a list.

Best of 5 runs with `world=True, views=True` on the largest of 127 recordings that were used for tests, a naval server recording of 24 parts and 61 MB. The Rust column is the same work with wrpl-reconstruct alone. Python 3.13 on Linux, Ryzen 5 3600X, with other programs running:

| Work | Python | Rust |
|---|---|---|
| Open and reconstruct | 4.0 s | 4.0 s |
| Peak memory of the process | 150 MiB | 136 MiB |
| World at 200 times | 23 ms | 20 ms |
| Time and position of 723,634 motion samples | 193 ms | 14 ms |
| Time and kind of 27,928 events | 7.8 ms | 0.4 ms |

Other threads run during `open`, `reconstruct` and `world_at`, and reports can be shared between threads. A reconstruction cannot be interrupted with Ctrl+C before it ends.

[CONTRIBUTING.md](https://github.com/bruno-kunert/wrpl-python/blob/main/CONTRIBUTING.md) has the checks, and [docs/design.md](https://github.com/bruno-kunert/wrpl-python/blob/main/docs/design.md) explains how the package is built.

## License

MIT or Apache-2.0, at your choice. The [third-party notices](https://github.com/bruno-kunert/wrpl-python/blob/main/THIRD-PARTY-NOTICES.md) list what the wheels link.

War Thunder and Gaijin are names of their respective rights holders and appear only to identify the format. The project is not affiliated with them.
