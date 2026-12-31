"""Recorded states of vehicles, on `data/states`, `data/states_parts` and `data/states_clock`."""

import gc

import pytest

import wrpl
from conftest import parts, reason


def load(name: str = "states", limits: wrpl.Limits | None = None) -> wrpl.Report:
    return wrpl.open(parts(name)).reconstruct(vehicle_states=True, limits=limits)


def of(vehicle: wrpl.Vehicle) -> wrpl.VehicleHistory:
    history = vehicle.history
    assert history is not None and history.id == vehicle.id
    return history


@pytest.fixture(scope="module")
def report() -> wrpl.Report:
    return load()


@pytest.fixture(scope="module")
def tank(report: wrpl.Report) -> wrpl.VehicleHistory:
    return of(report.vehicles[0])


def times(spans: wrpl.Records[wrpl.Span[object]]) -> list[tuple[int | None, int | None]]:
    return [(span.first.time_ms, span.last.time_ms) for span in spans]


def test_rounds_and_loading(tank: wrpl.VehicleHistory) -> None:
    gun, other = tank.weapons
    assert [(w.turret_slot, w.weapon_position) for w in tank.weapons] == [(0, None), (2, None)]
    assert times(gun.loads) == [(1_000, 1_000), (3_000, 9_000), (21_980, 21_980)]
    assert [(s.value.rounds, s.value.by_group) for s in gun.loads[:2]] == [
        (30, [20, 10]),
        (29, [19, 10]),
    ]
    span = gun.load_at(8_000)
    assert span == gun.loads[1] == gun.load_at(span.first)
    loading = span.value.loading
    assert loading is not None and (loading.loaded_group, loading.next_group) == (0, 1)
    assert (loading.start_seconds, loading.ready_seconds) == (3, 9.5)
    assert (loading.remaining_seconds(8_000), loading.remaining_seconds(12_000)) == (1.5, 0)
    # The last record confirms the value, and then it ages.
    assert [span.age_ms(t) for t in (0, 3_000, 9_000, 9_500)] == [0, 0, 0, 500]
    # Neither no limit nor no time is 0.
    unlimited = other.load_at(8_000).value
    assert (unlimited.rounds, unlimited.by_group) == (None, [None])
    assert unlimited.loading is not None and unlimited.loading.ready_seconds is None
    assert unlimited.loading.remaining_seconds(8_000) is None
    assert reason(gun.load_at, 999) == "not_observed"


def test_aircraft_have_no_loading(report: wrpl.Report) -> None:
    plane = of(report.vehicles[2])
    guns, bombs = plane.weapons
    assert (bombs.turret_slot, bombs.weapon_position) == (None, 1)
    first, second = (s.value for s in bombs.loads)
    assert (first.rounds, second.rounds, second.by_group) == (60, 59, [29, 30])
    assert first.loading is None and guns.loads[0].value.by_group == []
    assert len(plane.crew) == 0 and reason(plane.crew_at, 5_000) == "not_observed"


def test_repairs(tank: wrpl.VehicleHistory) -> None:
    done, stopped, running = tank.repairs
    assert [r.is_completed for r in tank.repairs] == [True, False, None]
    assert done.end is not None and done.end.time_ms == 8_500
    assert [o.time_ms for o in done.restored] == [8_500] and done.seconds_left_at_end == 0
    # A part that was restored while the repair ran does not belong to its end.
    assert [o.time_ms for o in tank.restored] == [8_500, 11_500]
    assert len(stopped.restored) == 0 and stopped.seconds_left_at_end == 11
    assert [s.value.seconds for s in stopped.countdown] == [8, 12]
    assert stopped.countdown[1] == tank.repair[3] and stopped.countdown[-1:] == tank.repair[3:4]
    assert (running.end, running.seconds_left_at_end) == (None, None)
    countdown = tank.repair_at(8_200).value
    assert (countdown.seconds, countdown.last_seconds) == (1, 0.5)
    assert countdown.remaining_seconds(8_200) == pytest.approx(0.3)
    idle = tank.repair_at(9_000).value
    assert (idle.seconds, idle.remaining_seconds(9_000)) == (None, None)
    part = done.restored[0].value
    assert (part.part, part.global_part, part.target_relative_hp) == (5, 40, 1)


def test_interrupted_replenishment(tank: wrpl.VehicleHistory) -> None:
    bullets, rockets = tank.replenishment
    assert (bullets.kind, rockets.kind) == ("bullet", "rocket")
    paused, ran_out = bullets.ends
    assert (paused[1], ran_out[1]) == ("paused", "ran_out")
    assert paused[0] == bullets.countdown[0] and ran_out[0] == bullets.countdown[1]
    # Nothing was recorded during the pause, so only the last record tells how far it came.
    during = bullets.countdown_at(19_000)
    assert (during.value.last_seconds, during.age_ms(19_000)) == (2, 5_000)
    assert during.value.remaining_seconds(19_000) == -3
    assert [end for _, end in rockets.ends] == ["stopped"]
    assert rockets.countdown_at(15_000).value.seconds is None


def test_crew_and_healing(tank: wrpl.VehicleHistory) -> None:
    lost = tank.crew_at(5_000).value
    assert (lost.alive, [m.is_lost for m in lost.members]) == (2, [False, True, False])
    assert [m.replacement_seconds for m in lost.members] == [None, 12, None]
    replaced = tank.crew_at(16_000).value
    assert [m.occupant for m in replaced.members] == [0, 2, None]
    healed = tank.crew_at(21_000).value
    assert (replaced.healing_ready_seconds, healed.healing_ready_seconds) == (None, 81)
    assert [s.value for s in tank.healing_part] == [None, 1639, None]
    assert tank.healing_part_at(17_000).value == 1639
    assert tank.healing_at(18_000).value.remaining_seconds(18_000) == 3


def test_the_flag_of_a_position_is_not_the_regeneration(tank: wrpl.VehicleHistory) -> None:
    assert [(s.first.time_ms, s.value) for s in tank.regenerating] == [
        (1_000, False),
        (10_000, True),
        (12_000, False),
    ]
    # The flag is still set in the last layout, and was before there was any regeneration.
    for time_ms in (5_000, 17_000):
        assert tank.crew_at(time_ms).value.members[0].regenerating_flag is True
        assert tank.regenerating_at(time_ms).value is False


def test_fires_and_extinguishers(tank: wrpl.VehicleHistory) -> None:
    assert [s.value.is_burning for s in tank.fire] == [False, True, False, True]
    (part,) = tank.fire_at(5_000).value.parts
    assert (part.part, part.global_part, part.fire_params) == (5, 40, 27)
    used, open_end = tank.extinguishings
    assert (used.is_completed, open_end.is_completed) == (True, None)
    assert used.end == tank.extinguisher[2] and open_end.end is None
    (start,) = used.records
    assert (start.value.count, start.value.seconds, start.value.crew_busy_seconds) == (2, 2, 5)
    after = tank.extinguisher_at(8_000).value
    assert (after.count, after.seconds, after.ready_seconds) == (1, None, 22)


def test_stowage(tank: wrpl.VehicleHistory) -> None:
    stowage = tank.stowage_at(17_000).value
    assert stowage.timer_seconds == [6, None]
    # As many as fit is neither empty nor a number.
    assert [(p.is_empty, p.amount, p.raw_kind) for p in stowage.places] == [
        (True, None, None),
        (False, None, 0),
        (False, 5, 3),
    ]


def test_a_reused_entity_starts_without_a_state(report: wrpl.Report) -> None:
    old, new = (of(v) for v in report.vehicles if v.id.entity == 20 << 10)
    assert old.id != new.id and old != new and len({old, new, of(report.vehicles[0])}) == 2
    assert old.removed is not None and old.removed.time_ms == 25_000
    assert old.fire_at(24_999).value.is_burning
    assert reason(old.fire_at, 25_000) == reason(old.weapons[0].load_at, 27_000) == "removed"
    assert new.removed is None and new.weapons[0].load_at(27_000).value.rounds == 40
    assert reason(new.weapons[0].load_at, 26_500) == reason(new.fire_at, 27_000) == "not_observed"
    # The record between the two belongs to neither, and one was damaged.
    assert report.issues["vehicle_states_unit_index_unbound"] == 1
    assert report.issues["vehicle_states_decode"] == 1


def test_what_was_never_recorded_is_no_empty_state(report: wrpl.Report) -> None:
    truck = report.vehicles[3]
    assert truck.model == "demo/truck" and truck.history is None


def test_times_outside_the_recording(report: wrpl.Report) -> None:
    gun = of(report.vehicles[1]).weapons[0]
    assert gun.load_at(30_000) == gun.loads[-1]
    assert reason(gun.load_at, 30_001) == "after_end"
    # A packet has no such end.
    assert gun.load_at(wrpl.Moment(10**9)) == gun.loads[-1]
    with pytest.raises(TypeError, match="a Packet or a Moment"):
        gun.load_at("0")  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="4294967295"):
        gun.loads[0].age_ms(-1)


def test_a_missing_part() -> None:
    report = load("states_parts")
    (gap,) = report.part_gaps
    assert (gap.from_part, gap.to_part) == (3, 7)
    old, new = (of(vehicle) for vehicle in report.vehicles)
    gun, repair = old.weapons[0], old.repairs[0]
    assert gun.load_at(2_000).value.rounds == 2 and old.fire_at(2_000).value.is_burning
    for time_ms in (2_001, 5_100, 7_000):
        assert reason(gun.load_at, time_ms) == reason(old.fire_at, time_ms) == "missing_part"
    assert (repair.end, repair.is_completed) == (None, None)
    assert reason(new.weapons[0].load_at, 6_500) == "not_observed"
    assert new.weapons[0].load_at(7_000).value.rounds == 1


def test_a_seek_entry_knows_no_vehicle() -> None:
    recording = wrpl.open(parts("states_parts")[:4])
    report = recording.reconstruct(vehicle_states=True, seek_part=2)
    assert report.is_partial and len(report.vehicles) == 0
    # The records are counted, not lost.
    assert sum(n for name, n in report.issues.items() if name.startswith("vehicle_states_")) == 3


def test_a_time_over_which_the_clock_goes_back() -> None:
    (tank,) = load("states_clock").vehicles
    history = of(tank)
    (gun,), (repair,) = history.weapons, history.repairs
    assert [(s.first.time_ms, s.value.rounds) for s in gun.loads] == [
        (1_000, 9),
        (3_000, 8),
        (2_000, 7),
        (4_000, 6),
    ]
    assert reason(gun.load_at, 2_000) == reason(gun.load_at, 2_999) == "untimed"
    assert [gun.load_at(t).value.rounds for t in (1_999, 3_000, 4_000)] == [9, 7, 6]
    # A packet names one state.
    assert [gun.load_at(s.first) for s in gun.loads] == list(gun.loads)
    assert repair.end is not None and len(repair.restored) == 1
    assert (repair.seconds_left_at_end, repair.is_completed) == (None, None)


@pytest.mark.parametrize(
    "limits", [wrpl.Limits(vehicle_states=12), wrpl.Limits(retained_bytes=12_000)]
)
def test_a_limit_ends_all_lists(report: wrpl.Report, limits: wrpl.Limits) -> None:
    cut = load(limits=limits)
    assert "vehicle_states" in cut.truncated and "vehicle_states" not in report.truncated
    tank = of(cut.vehicles[0])
    assert tank.ended is not None and tank.ended.time_ms is not None
    assert tank.crew.is_truncated and tank.weapons[0].loads.is_truncated
    assert reason(tank.crew_at, tank.ended) == reason(tank.crew_at, tank.ended.time_ms) == "ended"
    whole, before = of(report.vehicles[0]), tank.ended.time_ms - 1
    assert tank.crew_at(before).value == whole.crew_at(before).value
    assert whole.ended is None and not whole.crew.is_truncated


def test_states_need_a_request() -> None:
    recording = wrpl.open(parts("states"))
    assert wrpl.Limits().vehicle_states == 1_000_000
    with pytest.raises(ValueError, match="can be 0"):
        wrpl.Limits(vehicle_states=0)
    report = recording.reconstruct()
    with pytest.raises(wrpl.NotRequestedError, match="vehicle_states=True"):
        _ = report.vehicles[3].history
    assert not any(name.startswith("vehicle_states") for name in report.issues)
    # They change nothing else.
    both = recording.reconstruct(vehicle_states=True)
    assert repr(both.events[:]) == repr(report.events[:]) and len(both.events) > 0
    assert repr(both.final_world().vehicles) == repr(report.final_world().vehicles)
    alone = recording.reconstruct(timeline=False, vehicle_states=True)
    assert len(of(alone.vehicles[0]).crew) == 4


def test_objects_outlive_the_report() -> None:
    report = load()
    history = of(report.vehicles[0])
    loads = iter(history.weapons[0].loads)
    ends = iter(history.replenishment[0].ends)
    repair, used = history.repairs[0], history.extinguishings[0]
    span = next(loads)
    del report, history
    gc.collect()
    assert [s.value.rounds for s in loads] == [29, 30]
    assert [end for _, end in ends] == ["paused", "ran_out"]
    assert repair.is_completed and repair.countdown[0].value.seconds == 1 and used.is_completed
    del loads, repair, used
    gc.collect()
    assert span.value.by_group == [20, 10]


def test_sequences_are_lazy_and_equal(tank: wrpl.VehicleHistory) -> None:
    for sequence in (tank.weapons, tank.repairs, tank.extinguishings, tank.replenishment):
        assert list(sequence) == sequence[:] == [sequence[i] for i in range(len(sequence))]
        assert len(set(sequence)) == len(sequence)
    for spans in (tank.repair, tank.crew, tank.fire, tank.stowage, tank.regenerating):
        assert spans[-1] == spans[len(spans) - 1] and spans[0] != spans[1]
        with pytest.raises(IndexError):
            spans[len(spans)]
    # A part of a list ends where it ends.
    countdown = tank.repairs[0].countdown
    assert len(countdown) == 1 and countdown[-1] == countdown[0]
    with pytest.raises(IndexError):
        countdown[1]


def test_a_span_has_no_truth(tank: wrpl.VehicleHistory) -> None:
    span = tank.regenerating_at(1_000)
    with pytest.raises(TypeError, match="use its value"):
        bool(span)
    match span.value, tank.crew_at(4_000).value:
        case False, wrpl.Crew(alive=alive, members=[_, wrpl.CrewMember(is_lost=True), _]):
            assert alive == 2
        case other:
            pytest.fail(repr(other))
