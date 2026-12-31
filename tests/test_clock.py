"""Lookups by time where the packet clock goes back, on `data/steps`, and over missing parts whose
clocks overlap, on `data/gaps`."""

from collections.abc import Callable
from typing import Any

import pytest

import wrpl
from conftest import parts, reason

Lookup = Callable[[Any], object]


def load(name: str, limits: wrpl.Limits | None = None) -> wrpl.Report:
    recording = wrpl.open(parts(name))
    return recording.reconstruct(world=True, views=True, vehicle_states=True, limits=limits)


@pytest.fixture(scope="module")
def steps() -> wrpl.Report:
    return load("steps")


def lookups(report: wrpl.Report) -> dict[str, Lookup]:
    """One of every kind, each with a value that names its place in the recording."""
    (tank,), (player,), mission = report.vehicles, report.players, report.mission
    history = tank.history
    assert history is not None

    def tickets(when: Any) -> int | None:
        found = mission.team_at(1, when).tickets
        return None if found is None else found.value // 100

    return {
        "tickets": tickets,
        "kills": lambda when: player.statistic_at("kills", when).value,
        "aim": lambda when: player.view_at(when).at,
        "view": lambda when: tank.view_at(when).at,
        "rounds": lambda when: history.weapons[0].load_at(when).value.rounds,
        "world": lambda when: report.world_at(when).time_ms,
        "vehicle": lambda when: repr(tank.state_at(when)),
        "resolve": report.resolve,
    }


def test_only_the_times_that_the_clock_goes_back_over_are_open(steps: wrpl.Report) -> None:
    assert steps.regressed_times == [
        range(2_000, 3_000),
        range(5_000, 6_000),
        range(8_000, 9_000),
    ]
    world = {"world", "vehicle", "resolve"}
    for name, lookup in lookups(steps).items():
        expected = "clock_regression" if name in world else "untimed"
        for times in steps.regressed_times:
            assert reason(lookup, times.start) == reason(lookup, times.stop - 1) == expected, name
            lookup(times.start - 1)
            lookup(times.stop)


def test_the_times_between_two_steps_are_known(steps: wrpl.Report) -> None:
    all_lookups = lookups(steps)
    # The values count the records in packet order, so 3 is the one after the first step.
    for time_ms, count in ((1_999, 1), (3_000, 3), (4_999, 4), (6_000, 6), (7_999, 7), (9_000, 8)):
        when = steps.resolve(time_ms)
        assert when.is_exact
        for name in ("tickets", "kills", "rounds"):
            assert all_lookups[name](time_ms) == all_lookups[name](when) == count, name
        for name in ("aim", "view", "vehicle"):
            assert all_lookups[name](time_ms) == all_lookups[name](when), name
        assert steps.world_at(time_ms).time_ms == steps.world_at(when).time_ms


def test_a_packet_always_names_a_state(steps: wrpl.Report) -> None:
    all_lookups = lookups(steps)
    tickets = steps.mission.tickets(1)
    assert [t.time_ms for t in tickets] == [1000, 3000, 2000, 4000, 6000, 5000, 7000, 9000]
    for count, change in enumerate(tickets, 1):
        assert all_lookups["tickets"](change.at) == count
        assert steps.world_at(change.at).time_ms == change.time_ms


def test_the_highest_clock_is_not_the_last_one(steps: wrpl.Report) -> None:
    assert (steps.end_ms, steps.highest_ms) == (8_000, 9_000)
    all_lookups = lookups(steps)
    for name in ("world", "vehicle", "resolve"):
        assert reason(all_lookups[name], 9_001) == "beyond_observed_time"
    assert reason(all_lookups["rounds"], 9_001) == "after_end"
    # These give the last value.
    for name in ("tickets", "kills", "aim", "view"):
        assert all_lookups[name](9_001) == all_lookups[name](9_000)


def test_a_clock_in_order_has_no_such_times(demo: wrpl.Report) -> None:
    assert (demo.regressed_times, demo.highest_ms) == ([], demo.end_ms)


def test_a_recording_without_the_end_marker(demo: wrpl.Report) -> None:
    report = wrpl.open(parts("demo")[0]).reconstruct(world=True)
    highest = report.highest_ms
    assert highest is not None and highest == report.end_ms != demo.highest_ms
    assert reason(report.resolve, highest) == "incomplete_tail"
    assert report.world_at(highest - 1).scope == "from_start"
    assert reason(report.resolve, highest + 1) == "beyond_observed_time"
    assert report.mission.match_at(highest + 1).phase == report.mission.match_at(highest).phase


def test_a_missing_part_comes_before_a_step() -> None:
    report = load("gaps")
    assert [(gap.last_ms, gap.next_ms) for gap in report.part_gaps] == [
        (1_000, 3_000),
        (4_000, 3_500),
    ]
    assert (report.regressed_times, report.highest_ms) == ([range(3_500, 4_000)], 7_000)
    (tank, _), mission = report.vehicles, report.mission
    assert tank.history is not None
    rounds = tank.history.weapons[0].load_at
    # In the first one, and on both sides of the second one.
    for time_ms in (1_001, 2_999, 3_500, 3_999):
        for lookup in (rounds, mission.match_at, report.world_at, report.resolve, tank.view_at):
            assert reason(lookup, time_ms) == "missing_part"
        assert reason(mission.team_at, 1, time_ms) == "missing_part"
    tickets = [mission.team_at(1, t).tickets for t in (1_000, 3_000, 3_499, 4_001)]
    assert [None if t is None else t.value for t in tickets] == [800, 700, 700, 500]
    assert rounds(5_000).value.rounds == 9


def test_a_list_that_ends_before_a_missing_part() -> None:
    report = load("gaps", wrpl.Limits(mission_events=1))
    assert report.truncated == ["mission"]
    assert reason(report.mission.team_at, 1, 1_000) == "ended"
    assert reason(report.mission.team_at, 1, 2_000) == "missing_part"
    assert reason(report.mission.team_at, 1, 3_000) == "ended"


def test_a_limit_before_a_step(steps: wrpl.Report) -> None:
    # Each keeps the values up to 4000 ms, or fewer.
    limits = {
        "world": wrpl.Limits(world_changes=12),
        "vehicle_states": wrpl.Limits(vehicle_states=4),
        "mission": wrpl.Limits(mission_events=4),
    }
    for name, limit in limits.items():
        cut = load("steps", limit)
        assert cut.truncated == [name]
        assert (cut.regressed_times, cut.highest_ms) == (steps.regressed_times, steps.highest_ms)
        own, whole = lookups(cut), lookups(steps)
        lookup = {"world": "world", "vehicle_states": "rounds", "mission": "tickets"}[name]
        ended = "not_retained" if name == "world" else "ended"
        # The clock is known also where the values are not.
        open_time = "clock_regression" if name == "world" else "untimed"
        assert own[lookup](1_500) == whole[lookup](1_500)
        assert reason(own[lookup], 2_500) == reason(own[lookup], 5_500) == open_time
        assert reason(own[lookup], 7_500) == ended
