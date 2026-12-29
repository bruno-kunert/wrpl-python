"""Turret angles, on `data/combat` with a tank, a ship and a missing part, and on `data/clock`."""

import math

import pytest

import wrpl
from conftest import parts, reason


@pytest.fixture(scope="module")
def report() -> wrpl.Report:
    return wrpl.open(parts("combat")).reconstruct(turrets=True, views=True, world=True)


def test_slots_keep_their_number(report: wrpl.Report) -> None:
    tank = report.vehicles[0]
    (state,) = tank.turrets
    assert (state.time_ms, state.provenance, state.value.carrier) == (100, "observed", "f074")
    first, none, last = state.value.turrets
    assert first is not None and none is None and last is not None
    assert (first.slot, last.slot) == (0, 2)
    # Where it points, and where it is driven to.
    assert first.current.yaw_degrees == pytest.approx(63 * 180 / 127)
    assert first.commanded.yaw_degrees == pytest.approx(90, abs=0.01)
    assert first.current.elevation_degrees == pytest.approx(31 * 180 / 127)
    assert first.commanded.elevation_degrees == pytest.approx(45, abs=0.01)


def test_only_a_known_mount_gives_a_direction(report: wrpl.Report) -> None:
    tank, _, ship = report.vehicles
    first, _, last = tank.turrets[0].value.turrets
    assert first is not None and last is not None
    # The hull has a quarter turn, and the turret another one.
    x, y, z = first.commanded.direction or (0, 0, 0)
    assert (x, y, z) == pytest.approx((-math.sqrt(0.5), math.sqrt(0.5), 0), abs=1e-3)
    assert first.current.direction != first.commanded.direction
    # The aim of the player is another record.
    assert tank.view_at(300).value.aim == (1, 0, 0)
    assert last.current.direction is None and last.commanded.direction is None
    (turret,) = ship.turrets[0].value.turrets
    assert ship.unit_type == 5 and turret is not None and turret.current.direction is None


def test_the_latest_state_at_a_moment(report: wrpl.Report) -> None:
    tank, truck, ship = report.vehicles
    state = tank.turrets_at(1_000)
    assert state == tank.turrets[0] == tank.turrets_at(state.at) == tank.turrets_at(100)
    assert state.age_ms(1_000) == 900
    assert reason(tank.turrets_at, 99) == "not_observed"
    assert reason(tank.turrets_at, wrpl.Moment(state.at.index - 1)) == "not_observed"
    assert reason(tank.turrets_at, 1_500) == "removed"
    assert reason(tank.turrets_at, 3_000) == reason(tank.turrets_at, 6_000) == "missing_part"
    assert reason(truck.turrets_at, 1_000) == "not_observed" and len(truck.turrets) == 0
    assert ship.turrets_at(6_000).time_ms == 5_100


def test_a_time_over_which_the_clock_goes_back() -> None:
    (tank,) = wrpl.open(parts("clock")).reconstruct(turrets=True).vehicles
    assert [o.time_ms for o in tank.turrets] == [1_000, 3_000, 2_000, 4_000]
    assert reason(tank.turrets_at, 2_000) == reason(tank.turrets_at, 2_999) == "untimed"
    assert tank.turrets_at(1_999) == tank.turrets[0]
    assert tank.turrets_at(3_000) == tank.turrets[2]
    assert [tank.turrets_at(o.at) for o in tank.turrets] == list(tank.turrets)


def test_a_view_without_a_clock_says_nothing_about_turrets() -> None:
    report = wrpl.open(parts("untimed")).reconstruct(turrets=True, views=True)
    tank, truck = report.vehicles
    assert [o.time_ms for o in truck.views] == [None] and len(truck.turrets) == 0
    for time_ms in (500, 3_500, 4_500):
        assert reason(truck.view_at, time_ms) == "untimed"
        assert reason(truck.turrets_at, time_ms) == "not_observed"
    assert tank.turrets_at(3_500).time_ms == 1_000


def test_views_and_turrets_are_requested_apart() -> None:
    recording = wrpl.open(parts("combat"))
    turrets = recording.reconstruct(turrets=True).vehicles[0]
    views = recording.reconstruct(views=True).vehicles[0]
    assert len(turrets.turrets) == len(views.views) == 1
    with pytest.raises(wrpl.NotRequestedError, match="views=True"):
        _ = turrets.views
    with pytest.raises(wrpl.NotRequestedError, match="views=True"):
        turrets.view_at(300)
    with pytest.raises(wrpl.NotRequestedError, match="turrets=True"):
        views.turrets_at(300)


def test_a_limit_ends_views_and_turrets_together() -> None:
    recording = wrpl.open(parts("clock"))
    # Each slot counts.
    report = recording.reconstruct(turrets=True, limits=wrpl.Limits(views=2))
    (tank,) = report.vehicles
    assert report.truncated == ["turrets"] and tank.turrets.is_truncated
    assert len(tank.turrets) == 2 and reason(tank.turrets_at, 4_000) == "ended"
    both = recording.reconstruct(turrets=True, views=True, limits=wrpl.Limits(views=2))
    assert both.truncated == ["views", "turrets"]
