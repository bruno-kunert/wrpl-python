"""Tickets, objectives and phases, on `data/combat` with a missing part and on `data/clock`."""

import copy
import pickle

import pytest

import wrpl
from conftest import parts, reason

ZONE = wrpl.ObjectiveId("zone", 0)


@pytest.fixture(scope="module")
def mission() -> wrpl.Mission:
    return wrpl.open(parts("combat")).reconstruct().mission


def test_objectives(mission: wrpl.Mission) -> None:
    assert (mission.score_limit, mission.time_limit_minutes) == (900, 25)
    kinds = {str(o.id): o.kind for o in mission.objectives}
    assert kinds == {
        "zone 0": "capture_zone",
        "zone 1": "bombing_zone",
        "zone 2": "capture_zone",
        "airfield 2": "airfield",
        "task 0": "task",
        "zone 0#1": "capture_zone",
    }
    cylinder, sphere, polygon, field, task, _ = mission.objectives
    # The matrix has the radii of a cylinder, but the diameters of a sphere.
    assert cylinder.area is not None and sphere.area is not None and polygon.area is not None
    assert (cylinder.area.shape, cylinder.area.center) == ("cylinder", (100, 5, 200))
    assert cylinder.area.half_axes == cylinder.area.axes == ((20, 0, 0), (0, 20, 0), (0, 0, 20))
    assert sphere.area.axes[0] == (30, 0, 0)
    assert sphere.area.half_axes is not None and sphere.area.half_axes[0] == (15, 0, 0)
    assert polygon.area.half_axes is None
    assert polygon.area.corners == [(0, 0, 0), (10, 0, 0), (0, 0, 10)]
    assert [(o.value, o.time_ms) for o in cylinder.areas] == [(cylinder.area, 20)]
    assert field.runway == ((1, 2, 3), (4, 5, 6)) and field.ship is None
    assert field.name == "field" and field.area is None and field.areas == []
    assert (task.name, task.time_limit_seconds, task.runway) == ("take_the_zone", 600, None)
    assert cylinder.name is None and cylinder.created.index == 3


def test_an_objective_is_found_by_its_id(mission: wrpl.Mission) -> None:
    later = mission.objective(wrpl.ObjectiveId("zone", 0, 1))
    assert later == mission.objectives[5] != mission.objective(ZONE)
    assert pickle.loads(pickle.dumps(later.id)) == copy.copy(later.id) == later.id
    assert len({ZONE, mission.objectives[0].id, later.id}) == 2
    assert repr(later.id) == "<ObjectiveId zone 0#1>"
    for unknown in (wrpl.ObjectiveId("task", 9), wrpl.ObjectiveId("bridge", 0)):
        with pytest.raises(KeyError):
            mission.objective(unknown)


def test_events_are_first_values_and_changes(mission: wrpl.Mission) -> None:
    owner = [e for e in mission.objective(ZONE).events if e.kind == "owner"]
    # Nothing was known before the first one. Before the second one, nobody owned the zone.
    assert [(e.is_first, e.before, e.after) for e in owner] == [
        (True, None, None),
        (False, None, 1),
    ]
    assert [e.provenance for e in owner] == ["observed", "reconstructed"]
    values = {e.kind: e.after for e in mission.events if e.is_first}
    assert (values["phase"], values["time_left"], values["status"]) == ("in_flight", 1200, "active")
    assert values["integrity"] == 0.5
    defined = mission.events[0]
    assert (defined.kind, defined.is_first, defined.after) == ("defined", False, None)
    assert defined.objective == ZONE and defined.team is None
    assert defined == mission.events[0] != mission.events[1]


def test_tickets(mission: wrpl.Mission) -> None:
    assert [(o.value, o.time_ms) for o in mission.tickets(2)] == [(900, 300), (850, 1450)]
    # The one after the missing part is a first value again.
    first, second = (e for e in mission.events if e.kind == "tickets" and e.team == 1)
    assert (first.after, second.before, second.after) == (900, None, 500) and second.is_first
    assert len(mission.tickets(3)) == 0
    with pytest.raises(OverflowError):
        mission.tickets(-1)


def test_a_state_at_a_moment(mission: wrpl.Mission) -> None:
    zone, bombing = mission.objectives[:2]
    state = zone.state_at(1_399)
    assert state.owner is not None and state.owner.value is None
    assert state.progress is not None and state.progress.value == -50
    assert state.capturing is not None and state.capturing.value == 1
    assert state.integrity is None and state.active is None and state.is_disabled is False
    taken = zone.state_at(1_400)
    assert taken.owner is not None and taken.owner.value == 1
    assert taken.owner.age_ms(1_500) == 100
    assert zone.state_at(taken.owner.at).owner == taken.owner
    assert bombing.state_at(1_500).is_disabled is True
    team = mission.team_at(2, 1_500)
    assert team.tickets is not None and team.tickets.value == 850 and team.team_score is None
    match = mission.match_at(1_500)
    assert match.phase is not None and match.phase.value == "in_flight"


def test_why_a_state_is_not_known(mission: wrpl.Mission) -> None:
    zone, _, _, _, _, later = mission.objectives
    assert reason(mission.team_at, 1, 299) == "not_observed"
    assert reason(mission.team_at, 3, 1_000) == "not_observed"
    assert reason(later.state_at, 1_500) == "not_observed"
    assert reason(zone.state_at, 1_700) == "replaced"
    assert reason(mission.match_at, 3_000) == "missing_part"
    # Nothing from before the missing part holds after it.
    assert reason(zone.state_at, 6_000) == reason(later.state_at, 6_000) == "missing_part"
    assert reason(mission.team_at, 2, 6_000) == "not_observed"
    tickets = mission.team_at(1, 6_000).tickets
    assert tickets is not None and tickets.value == 500


def test_captures_have_the_credited_players(mission: wrpl.Mission) -> None:
    (capture,) = mission.captures
    assert (capture.zone, capture.team, capture.at.time_ms) == (ZONE, 1, 1_400)
    assert capture.credited == [wrpl.PlayerId(3)]
    assert not capture.is_ambiguous and not capture.is_incomplete


def test_a_time_over_which_the_clock_goes_back() -> None:
    report = wrpl.open(parts("clock")).reconstruct()
    mission, (zone,) = report.mission, report.mission.objectives
    tickets = mission.tickets(1)
    assert [(o.value, o.time_ms) for o in tickets] == [
        (900, 1_000),
        (800, 3_000),
        (700, 2_000),
        (600, 4_000),
    ]
    for lookup in (mission.match_at, zone.state_at, lambda when: mission.team_at(1, when)):
        assert reason(lookup, 2_000) == reason(lookup, 2_999) == "untimed"
    # Before and after, each time has one state, and so has every packet.
    for time_ms, value in ((1_999, 900), (3_000, 700), (4_000, 600)):
        assert mission.team_at(1, time_ms).tickets == next(o for o in tickets if o.value == value)
    assert [mission.team_at(1, o.at).tickets for o in tickets] == list(tickets)


def test_a_record_without_a_clock_leaves_a_time_open() -> None:
    report = wrpl.open(parts("untimed")).reconstruct(world=True)
    mission, (zone,) = report.mission, report.mission.objectives
    assert [(o.value, o.time_ms) for o in mission.tickets(1)] == [
        (900, 1_000),
        (800, 3_000),
        (700, None),
        (600, 4_000),
    ]
    assert reason(mission.team_at, 1, 500) == "not_observed"
    # The tickets without a clock can be from these times, but not from the others. They say
    # nothing about the zone.
    for time_ms in (3_000, 3_999):
        assert reason(mission.team_at, 1, time_ms) == "untimed"
        assert zone.state_at(time_ms).owner == zone.state_at(1_000).owner
    for when, value in ((2_999, 900), (4_000, 600), (report.resolve(3_500), 700)):
        tickets = mission.team_at(1, when).tickets
        assert tickets is not None and tickets.value == value


def test_the_last_record_without_a_clock_leaves_the_end_open() -> None:
    recording = wrpl.open(parts("untimed"))
    # The list ends in the packet without a clock.
    events = len(recording.reconstruct().mission.events)
    for limit in range(1, 40):
        report = recording.reconstruct(limits=wrpl.Limits(mission_events=limit))
        if len(report.mission.events) == events - 2:
            assert reason(report.mission.team_at, 1, 3_500) == "untimed"
            assert reason(report.mission.team_at, 1, 4_000) == "ended"
            break
    else:
        pytest.fail("no limit ends the list there")


def test_a_limit_ends_the_mission() -> None:
    recording = wrpl.open(parts("combat"))
    # The objectives count as well as their areas, corners and events.
    report = recording.reconstruct(limits=wrpl.Limits(mission_events=30))
    mission = report.mission
    assert report.truncated == ["mission"] and mission.events.is_truncated
    assert mission.objectives.is_truncated and mission.tickets(1).is_truncated
    assert 0 < len(mission.events) < 35
    assert reason(mission.team_at, 1, 1_900) == "ended"


def test_a_seek_entry_has_no_state_before_it() -> None:
    report = wrpl.open(parts("seek")).reconstruct(seek_part=2)
    assert reason(report.mission.match_at, 20) == "missing_part"
