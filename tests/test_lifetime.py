"""Objects outlive what they came from, and threads share a report."""

import gc
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor

import pytest

import wrpl
from conftest import parts


def load() -> wrpl.Report:
    data = [p.read_bytes() for p in parts("demo")]
    return wrpl.open(data).reconstruct(world=True, views=True, names=True)


def test_objects_outlive_the_report() -> None:
    report = load()
    player = report.players[0]
    history = iter(player.history)
    event = next(history).event
    track = iter(report.vehicles[0].track)
    first = next(track)
    world = report.world_at(60_000)
    vehicle = world.vehicles[0]
    del report, world
    gc.collect()
    assert player.name == "Ada" and event.kind == "vehicle_identified"
    assert len(list(history)) == 20 and len(list(track)) == 205
    assert first.time_ms == 5_000 and vehicle.motion[0].time_ms == 60_000
    del player, history
    gc.collect()
    assert event.vehicles == [vehicle.id]


def test_new_collections_outlive_the_report() -> None:
    report = wrpl.open(parts("combat")).reconstruct(turrets=True)
    zone = report.mission.objectives[0]
    samples = iter(report.projectiles[0].samples)
    hits = report.projectiles[0].hits
    turrets = report.vehicles[0].turrets
    captures = report.mission.captures
    del report
    gc.collect()
    assert zone.state_at(1_400).owner is not None and zone.events[0].objective == zone.id
    assert [s.tick for s in samples] == [50, 102] and hits[0].kind == "hit"
    assert turrets[0].value.turrets[1] is None and captures[0].zone == zone.id


def test_client_camera_and_telemetry_outlive_the_report() -> None:
    report = wrpl.open(parts("client_flight")).reconstruct(client_camera=True, telemetry=True)
    hero = report.vehicles[0].id
    camera = report.client_camera
    camera_samples = iter(camera.samples)
    modes = camera.mode_changes
    telemetry = report.telemetry
    hero_samples = iter(telemetry.for_vehicle(hero))
    del report
    gc.collect()
    assert len(list(camera_samples)) == 8 and modes[0].value == 4
    assert camera.at(300).value.camera_index == 4
    assert len(list(hero_samples)) == 2 and telemetry.at(300).value.ias_mps is not None


def resident() -> int:
    with open("/proc/self/statm") as statm:
        return int(statm.read().split()[1]) * 4096


def test_repeated_use_does_not_leak() -> None:
    def work() -> None:
        report = load()
        for sequence in (report.events, report.players[0].history, report.vehicles[0].track):
            list(map(repr, sequence))
        for when in range(0, 240_000, 24_000):
            repr(report.world_at(when))
        with pytest.raises(wrpl.UnavailableError):
            report.world_at(300_000)

    try:
        resident()
    except OSError:
        pytest.skip("needs /proc")
    for _ in range(30):
        work()
    before = resident()
    for _ in range(100):
        work()
    # One report alone holds more than 600 KB.
    assert resident() - before < 8 << 20


def test_the_input_is_released() -> None:
    data = parts("client")[0].read_bytes()
    before = sys.getrefcount(data)
    recording = wrpl.open(data)
    report = recording.reconstruct()
    # The recording shares the bytes and the report does not need them.
    assert sys.getrefcount(data) == before + 1
    del recording
    assert sys.getrefcount(data) == before and len(report.players) == 3


def test_threads_share_a_report() -> None:
    report = load()
    expected = [e.kind for e in report.events]
    records = iter(report.events)

    def read(_: int) -> tuple[list[str], int]:
        times = range(0, 240_000, 40_000)
        return [e.kind for e in report.events], sum(len(report.world_at(t).vehicles) for t in times)

    with ThreadPoolExecutor(8) as pool:
        done = list(pool.map(read, range(32)))
        # One iterator gives each item once.
        shared = list(pool.map(lambda _: list(records), range(8)))
    assert all(kinds == expected for kinds, _ in done) and len({n for _, n in done}) == 1
    assert sorted(e.at.index for part in shared for e in part) == [
        e.at.index for e in report.events
    ]


def test_other_threads_run_during_a_reconstruction() -> None:
    recording = wrpl.open(parts("demo"))
    longest, stop = 0.0, threading.Event()

    def tick() -> None:
        nonlocal longest
        last = time.perf_counter()
        while not stop.is_set():
            time.sleep(0)
            now = time.perf_counter()
            longest, last = max(longest, now - last), now

    thread = threading.Thread(target=tick)
    thread.start()
    start = time.perf_counter()
    for _ in range(100):
        recording.reconstruct(world=True, views=True)
    whole = time.perf_counter() - start
    stop.set()
    thread.join()
    assert longest < whole / 4
