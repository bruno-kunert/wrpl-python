"""What a report gives, on synthetic recordings with known content."""

import collections.abc
import copy
import math
import pickle
import sys

import pytest

import wrpl
from conftest import parts

FIGHTER = wrpl.VehicleId(20 << 10, 1)


def test_metadata_needs_no_reconstruction() -> None:
    recording = wrpl.open(parts("demo"))
    assert recording.format_version == 0x18C37 and recording.is_supported
    assert recording.is_server and recording.difficulty == 0
    assert (recording.level, recording.mission) == ("levels/demo.bin", "demo_air_battle")
    assert [(p.number, p.has_results) for p in recording.parts] == [(0, False), (1, True)]
    assert "demo" not in repr(recording)


def test_a_part_can_be_a_path_or_bytes_in_any_order() -> None:
    first, second = parts("demo")
    for recording in (
        wrpl.open([str(second), first]),
        wrpl.open(part for part in (first.read_bytes(), second)),
    ):
        report = recording.reconstruct()
        assert report.is_clean and report.end_ms == 240_000
    alone = wrpl.open(first)
    assert len(alone.parts) == 1 and len(wrpl.open(first.read_bytes()).parts) == 1


def test_players_and_statistics(demo: wrpl.Report) -> None:
    ada, bjorn, chen, dana = demo.players
    assert [p.name for p in demo.players] == ["Ada", "Björn", "Chen", "Dana"]
    assert [p.team for p in demo.players] == [1, 1, 2, 2]
    assert ada.statistics is not None and ada.statistics["score"] == 150
    scores = ada.statistic("score")
    assert [(o.value, o.time_ms) for o in scores] == [(0, 1100), (100, 62100), (150, 90000)]
    assert ada.statistic_at("score", 89_999).value == 100
    score = ada.statistic_at("score", 89_999)
    assert (score.age_ms(89_999), score.age_ms(62_000)) == (27_899, -100)
    assert bjorn.vehicle_at(100_000) != bjorn.vehicle_at(150_000)
    assert [v.end is None for v in bjorn.vehicles] == [False, True]
    assert chen.result is not None and chen.result.player == chen.id
    assert demo.player(dana.id) == dana and demo.player_at(3, 60_000) == dana
    with pytest.raises(ValueError, match="air_severe_damage"):
        ada.statistic("skill")
    with pytest.raises(KeyError):
        demo.player(wrpl.PlayerId(9))


def test_the_bot_flag_depends_on_the_time(demo: wrpl.Report) -> None:
    bjorn = demo.players[1]
    assert [f.value for f in bjorn.bot_flags] == [True, False]
    assert bjorn.bot_flag_at(2_000).value is True
    assert bjorn.bot_flag_at(60_000).value is False
    # Before the first record it is not known, which is not False.
    with pytest.raises(wrpl.UnavailableError) as gap:
        bjorn.bot_flag_at(0)
    assert gap.value.reason == "not_observed"


def test_an_observation_has_no_truth(demo: wrpl.Report) -> None:
    flag = demo.players[1].bot_flag_at(60_000)
    with pytest.raises(TypeError, match="use its value"):
        bool(flag)
    assert flag == demo.players[1].bot_flags[-1]


def test_world_and_vehicles(demo: wrpl.Report) -> None:
    world = demo.world_at(60_000)
    assert (world.time_ms, world.scope, len(world.vehicles)) == (60_000, "from_start", 5)
    fighter = world.vehicle(FIGHTER)
    assert fighter is not None and fighter.state is not None and fighter.state.value == "alive"
    (sample,) = fighter.motion
    assert sample == max(
        (s for s in demo.vehicle(FIGHTER).track if s.at.index <= sample.at.index),
        key=lambda s: s.at,
    )
    assert demo.vehicle(FIGHTER).model == "demo/fighter"
    truck = demo.vehicles[4]
    assert truck.model == "demo/truck" and truck.owner_slot == -1
    state = truck.state_at(60_000)
    assert state is not None and state.motion == [] and state.is_dead is False
    # Created later, so it is not there. That is known.
    assert demo.vehicles[5].state_at(60_000) is None
    assert demo.final_world().time_ms == 240_000
    with pytest.raises(wrpl.UnavailableError) as gap:
        demo.world_at(240_001)
    assert gap.value.reason == "beyond_observed_time"


def test_a_packet_and_a_time_name_the_same_moment(demo: wrpl.Report) -> None:
    moment = demo.resolve(62_050)
    assert moment.is_exact
    kill = next(e for e in demo.events if e.kind == "vehicle_died")
    assert kill.at.index <= moment.packet
    chen = demo.vehicles[2]
    for when in (62_050, moment, kill.at, wrpl.Moment(kill.at.index)):
        state = chen.state_at(when)
        assert state is not None and state.is_dead
    before = chen.state_at(wrpl.Moment(kill.at.index - 1))
    assert before is not None and before.is_dead is False
    assert wrpl.Moment(3).is_exact is None


def test_views(demo: wrpl.Report) -> None:
    ada, bjorn = demo.players[:2]
    view = ada.view_at(60_000)
    assert view == demo.vehicle(FIGHTER).view_at(60_000)
    assert math.isclose(math.hypot(*view.value.aim), 1, rel_tol=1e-5)
    assert len(view.value.camera) == 4 and view.value.zoom == 1.5
    with pytest.raises(wrpl.UnavailableError) as gap:
        bjorn.view_at(60_000)
    assert gap.value.reason == "not_observed"


def test_events_are_typed_and_in_order(demo: wrpl.Report) -> None:
    order = [e.at.index for e in demo.events]
    assert order == sorted(order)
    hits = [e for e in demo.events if e.kind == "hit"]
    assert [h.repeat_of is None for h in hits] == [True, False, True]
    shell, _, missile = (h.detail for h in hits)
    assert isinstance(shell, wrpl.Hit) and isinstance(missile, wrpl.Hit)
    assert shell.detail is not None and missile.detail is not None
    flight = shell.detail.flight
    assert flight.is_explosion is False and flight.start is not None
    assert (flight.distance_from_launch, flight.start.horizontal_speed) == (731, 940)
    # A missile has no start of a round.
    assert missile.detail.flight.is_explosion and missile.detail.flight.start is None
    assert shell.parts[0].before == (0xF000, 0xF000)
    assert shell.parts[0].after == (0x9000, 0x9FFF)
    match next(e for e in demo.events if e.kind == "kill").detail:
        case wrpl.Kill(credited_slot=slot, victim=wrpl.Target(vehicle=vehicle)):
            assert (slot, vehicle) == (0, demo.vehicles[2].id)
        case other:
            pytest.fail(repr(other))


def test_history_shares_the_events(demo: wrpl.Report) -> None:
    ada = demo.players[0]
    kill = next(e for e in ada.history if e.kind == "kill_credited")
    assert kill.event in list(demo.events) and kill.basis == "report"
    assert kill.vehicle == kill.current_vehicle == FIGHTER and kill.current_gap is None
    first = ada.history[0]
    assert first.current_vehicle is None and first.current_gap == "no_reference"
    assert [e.kind for e in demo.vehicles[4].events][-1] == "vehicle_died"


def test_results_and_outcome(demo: wrpl.Report) -> None:
    results = demo.results
    assert results is not None and results.is_final and results.status == "success"
    assert [str(r.player) for r in results.rows] == ["0", "1", "2", "3"]
    outcome = demo.outcome
    assert (outcome.winner, outcome.winner_gap) == (2, None)
    assert outcome.teams_without_tickets == [1]
    assert outcome.debriefing is None


def test_records_are_a_sequence(demo: wrpl.Report) -> None:
    events = demo.events
    everything = list(events)
    assert len(everything) == len(events) == 74 and not events.is_truncated
    assert events[-1] == everything[-1] == events[73]
    assert events[70:] == everything[70:] and events[::-30] == everything[::-30]
    assert events[5:2] == [] and events[:0] == [] and events[:: 10**15] == everything[:1]
    assert events[1 :: sys.maxsize] == everything[1:2]
    assert events[:: -sys.maxsize] == everything[-1:]
    assert list(reversed(events)) == everything[::-1]
    for index in (74, -75, 10**30, -(10**30)):
        with pytest.raises(IndexError):
            events[index]
    with pytest.raises(TypeError):
        events["0"]  # type: ignore[call-overload]
    assert isinstance(iter(events), collections.abc.Iterator)
    assert isinstance(events, collections.abc.Iterable)


def test_identities() -> None:
    # The largest full ECS ID and packet are kept exactly.
    big = wrpl.VehicleId(2**32 - 1, 2**64 - 1)
    assert (big.entity, big.first_packet) == (2**32 - 1, 2**64 - 1)
    assert big > FIGHTER and len({big, copy.copy(big), pickle.loads(pickle.dumps(big))}) == 1
    assert str(FIGHTER) == "20:0@1"
    assert [str(wrpl.PlayerId(3)), str(wrpl.PlayerId(3, 1))] == ["3", "3#1"]
    packet = wrpl.Packet(5, 1, 2, None)
    moment = wrpl.Moment(5, True)
    episode = wrpl.EpisodeId(20 << 10, 1)
    assert episode != FIGHTER and episode != wrpl.ProjectileId(20 << 10, 1)
    assert str(episode) == "20:0@1"
    for value in (packet, moment, wrpl.PlayerId(3, 1), episode):
        assert pickle.loads(pickle.dumps(value)) == copy.deepcopy(value) == value
        assert hash(copy.copy(value)) == hash(value)
    assert wrpl.Moment(5) != moment and wrpl.Limits() == wrpl.Limits(entities=65_536)
    with pytest.raises(AttributeError):
        big.entity = 1  # type: ignore[misc]


def test_a_client_recording() -> None:
    report = wrpl.open(parts("client")).reconstruct(world=True, views=True, names=True)
    assert report.recorder_slot == 5
    first, second = (p for p in report.players if p.slot == 6)
    assert second.id == wrpl.PlayerId(6, 1) and first.replaced_at == second.since is not None
    # Not UTF-8, so the bytes are replaced.
    assert first.name == "\ufffd\ufffd"
    with pytest.raises(wrpl.UnavailableError) as gap:
        first.bot_flag_at(3_500)
    assert gap.value.reason == "replaced"
    results = report.results
    assert results is not None and results.status == "fail"
    # The last row is of an account that no slot had.
    assert [str(r.player) for r in results.rows] == ["5", "6", "None"]
    assert results.rows[2].team is None and results.rows[2].statistics == {"kills": 4}
    assert report.outcome.winner is None and report.outcome.winner_gap == "not_recorded"
    copies = [e.detail for e in report.events if e.kind == "client_hit"]
    assert [isinstance(h, wrpl.Hit) and h.detail is None for h in copies] == [False, True]
    assert isinstance(copies[0], wrpl.Hit) and copies[0].detail is not None
    assert copies[0].offender is None and copies[0].detail.role == "offender"
    # A client recording has no views, and packets without a clock have no time.
    assert all(len(v.views) == 0 for v in report.vehicles)
    assert report.events[0].time_ms is None and report.events[0].at.index == 1
    assert not report.resolve(1_000).is_exact
