"""Bad input raises a fitting exception, names no path and never panics."""

import contextlib
import copy
import pickle
import random
import struct
import zlib
from pathlib import Path
from typing import NoReturn

import pytest

import wrpl
from conftest import parts

FIRST, PART = (part.read_bytes() for part in parts("demo"))


def test_files(tmp_path: Path) -> None:
    private = tmp_path / "secret-name"
    good = parts("demo")[0]
    with pytest.raises(FileNotFoundError, match="input 2 of 2") as error:
        wrpl.open([good, private])
    assert "secret" not in str(error.value) and error.value.filename is None
    with pytest.raises(OSError) as directory:
        wrpl.open(tmp_path)
    assert tmp_path.name not in str(directory.value)
    private.write_text("no replay")
    with pytest.raises(wrpl.TruncatedRecordingError):
        wrpl.open(private)
    private.write_bytes(bytes(2000))
    with pytest.raises(wrpl.InvalidRecordingError, match="input 1 of 1: not a WRPL file") as text:
        wrpl.open(private)
    assert "secret" not in str(text.value) and not isinstance(
        text.value, wrpl.TruncatedRecordingError
    )


def test_a_file_that_goes_away(tmp_path: Path) -> None:
    path = tmp_path / "0000.wrpl"
    path.write_bytes(FIRST)
    recording = wrpl.open(path)
    path.unlink()
    with pytest.raises(FileNotFoundError):
        recording.reconstruct()


@pytest.mark.parametrize("argument", [None, 5, [None], ["a", 5], 1.5, bytearray(PART)])
def test_wrong_types(argument: object) -> None:
    with pytest.raises(TypeError, match="path of a file or its content"):
        wrpl.open(argument)  # type: ignore[arg-type]


def test_paths_and_files_that_cannot_be_a_part() -> None:
    with pytest.raises(ValueError, match="null byte"):
        wrpl.open("a\0b")
    with parts("demo")[0].open("rb") as file, pytest.raises(TypeError, match="its content"):
        wrpl.open(file)

    class Broken:
        def __fspath__(self) -> str:
            raise RuntimeError("own error")

        def __iter__(self) -> NoReturn:
            raise RuntimeError("own error")

    with pytest.raises(RuntimeError, match="own error"):
        wrpl.open(Broken())
    del Broken.__fspath__
    with pytest.raises(RuntimeError, match="own error"):
        wrpl.open(Broken())


def test_parts_that_do_not_fit() -> None:
    with pytest.raises(ValueError, match="no part"):
        wrpl.open([])
    with pytest.raises(wrpl.InvalidRecordingError, match="part"):
        wrpl.open([PART, PART])
    with pytest.raises(wrpl.InvalidRecordingError):
        wrpl.open([PART, *parts("client")])


def test_an_unsupported_format() -> None:
    data = bytearray(PART)
    data[4:8] = struct.pack("<I", 0x18C40)
    recording = wrpl.open(bytes(data))
    assert not recording.is_supported
    with pytest.raises(wrpl.UnsupportedFormatError):
        recording.reconstruct()


def test_a_file_that_was_cut_off() -> None:
    # The place of the results is behind the end, so the header is enough.
    with pytest.raises(wrpl.TruncatedRecordingError):
        wrpl.open(PART[:9000])
    recording = wrpl.open(FIRST[:9000])
    with pytest.raises(wrpl.TruncatedRecordingError) as error:
        recording.reconstruct()
    assert error.value.part == 0
    # Only the results section is damaged, so the report is there.
    report = wrpl.open([FIRST, PART[:-3]]).reconstruct()
    assert report.is_clean and len(report.players) == 4
    for lookup in (lambda: report.results, lambda: report.players[0].result):
        with pytest.raises(wrpl.TruncatedRecordingError):
            lookup()
    # Awards name the winner here. In the client recording, only the results would.
    assert report.outcome.winner == 2
    client = wrpl.open(parts("client")[0].read_bytes()[:-1]).reconstruct()
    assert client.outcome.winner_gap == "results_unreadable"


def test_exceptions_can_be_sent_to_another_process(demo: wrpl.Report) -> None:
    errors: list[BaseException] = []
    limits = wrpl.Limits(entities=2)
    for lookup in (
        lambda: wrpl.open(parts("demo")).reconstruct(limits=limits),
        lambda: demo.world_at(300_000),
        lambda: wrpl.open(parts("demo")).reconstruct().resolve(0),
    ):
        with pytest.raises(wrpl.WrplError) as error:
            lookup()
        errors.append(error.value)
    for own in errors:
        for other in (pickle.loads(pickle.dumps(own)), copy.copy(own)):
            assert type(other) is type(own)
            assert str(other) == str(own) and vars(other) == vars(own)
    assert isinstance(errors[0], wrpl.LimitError) and errors[0].last_packet is not None
    assert str(errors[1]) == "not known: beyond_observed_time"


@pytest.mark.parametrize("when", [-1, 2**32, 2**70])
def test_a_time_out_of_range(demo: wrpl.Report, when: int) -> None:
    for lookup in (demo.world_at, demo.resolve, demo.players[0].bot_flag_at):
        with pytest.raises(ValueError, match="4294967295"):
            lookup(when)


def test_a_moment_of_a_wrong_type(demo: wrpl.Report) -> None:
    for when in ("0", 1.5, None):
        with pytest.raises(TypeError, match="a Packet or a Moment"):
            demo.world_at(when)  # type: ignore[arg-type]
    with pytest.raises(TypeError, match="a time is an int in ms"):
        demo.resolve(wrpl.Moment(3))  # type: ignore[arg-type]
    assert demo.world_at(wrpl.Moment(2**64 - 1)).time_ms == 240_000


def read_history(history: wrpl.VehicleHistory, when: int) -> None:
    for name in dir(history):
        value = getattr(history, name)
        if isinstance(value, wrpl.Records):
            repr(value[:])
        elif name.endswith("_at"):
            with contextlib.suppress(wrpl.UnavailableError):
                repr(value(when))
    for weapon in history.weapons:
        repr(weapon.loads[:])
    for group in history.replenishment:
        repr((group.countdown[:], group.ends[:]))
    for repair in history.repairs:
        repr((repair.countdown[:], repair.restored[:], repair.seconds_left_at_end))
    for used in history.extinguishings:
        repr(used.records[:])


def read_everything(report: wrpl.Report) -> None:
    for sequence in (report.events, report.players, report.vehicles):
        repr(sequence[:])
    for player in report.players:
        repr((player.history[:], player.vehicles, player.bot_flags[:]))
    for vehicle in report.vehicles:
        repr((vehicle.track[:], vehicle.views[:], vehicle.turrets[:]))
        if (history := vehicle.history) is not None:
            read_history(history, (report.end_ms or 0) // 2)
    for projectile in report.projectiles:
        repr((projectile, projectile.launcher, projectile.samples[:], projectile.hits[:]))
    mission = report.mission
    repr((mission.events[:], mission.captures, [o.areas for o in mission.objectives]))
    repr((report.results, report.outcome, report.issues, report.final_world().vehicles))
    with contextlib.suppress(wrpl.UnavailableError):
        repr(report.world_at((report.end_ms or 0) // 2).vehicles)
    for lookup in (
        report.mission.match_at,
        *(o.state_at for o in report.mission.objectives),
        *(v.turrets_at for v in report.vehicles),
    ):
        with contextlib.suppress(wrpl.UnavailableError):
            repr(lookup((report.end_ms or 0) // 2))
    with contextlib.suppress(wrpl.NotRequestedError):
        cam = report.client_camera
        repr((cam.samples[:], cam.mode_changes[:], cam.local_players[:]))
        with contextlib.suppress(wrpl.UnavailableError):
            repr(cam.at((report.end_ms or 0) // 2))
        with contextlib.suppress(wrpl.UnavailableError):
            repr(cam.mode_at((report.end_ms or 0) // 2))
    with contextlib.suppress(wrpl.NotRequestedError):
        tel = report.telemetry
        repr((tel.samples[:], tel.observed_channels()))
        with contextlib.suppress(wrpl.UnavailableError):
            repr(tel.at((report.end_ms or 0) // 2))


def test_damaged_payloads_are_counted() -> None:
    """The damage is in the packets, behind the compression."""
    data = parts("zlib")[0].read_bytes()
    header, stream = data[:1234], zlib.decompress(data[1234:])
    whole = wrpl.open(data).reconstruct(world=True, views=True)
    assert whole.issues == {} and len(whole.vehicles[0].views) > 800
    choose = random.Random(2)
    issues: set[str] = set()
    errors = 0
    for _ in range(300):
        damaged = bytearray(stream)
        for _ in range(choose.randint(1, 6)):
            damaged[choose.randrange(len(damaged))] = choose.randrange(256)
        part = header + zlib.compress(damaged, 1)
        try:
            report = wrpl.open(part).reconstruct(
                world=True, views=True, turrets=True, vehicle_states=True
            )
        except wrpl.WrplError:
            errors += 1
            continue
        read_everything(report)
        issues |= report.issues.keys()
    assert errors < 250
    assert {"ecs_decode", "timeline_message_decode", "views_decode"} <= issues


def test_damaged_states_are_counted() -> None:
    packets = parts("states")[0].read_bytes()
    # The recording has one such record of its own.
    most = 1
    choose = random.Random(3)
    for _ in range(600):
        damaged = bytearray(packets)
        damaged[choose.randrange(1234, len(damaged))] = choose.randrange(256)
        try:
            report = wrpl.open(bytes(damaged)).reconstruct(
                world=True, views=True, turrets=True, vehicle_states=True
            )
        except wrpl.WrplError:
            continue
        read_everything(report)
        most = max(most, report.issues.get("vehicle_states_decode", 0))
    assert most > 1


def test_damaged_bytes_raise_only_known_errors() -> None:
    """A panic would be a `BaseException` and fail the test."""
    choose = random.Random(1)
    sources = [
        parts(name)[0].read_bytes()
        for name in ("demo", "client", "seek", "combat", "states", "client_flight")
    ]
    kinds = set()
    for _ in range(600):
        data = bytearray(choose.choice(sources))
        for _ in range(choose.randint(1, 8)):
            data[choose.randrange(len(data))] = choose.randrange(256)
        del data[choose.choice([len(data), choose.randrange(len(data))]) :]
        try:
            report = wrpl.open(bytes(data)).reconstruct(
                world=True,
                views=True,
                turrets=True,
                vehicle_states=True,
                client_camera=True,
                telemetry=True,
            )
            read_everything(report)
        except (wrpl.WrplError, ValueError) as error:
            kinds.add(type(error).__name__)
    assert {"InvalidRecordingError", "TruncatedRecordingError"} <= kinds
