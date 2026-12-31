"""Missing parts, seek entries, clock regressions, limits and what was not asked for."""

from collections.abc import Callable

import pytest

import wrpl
from conftest import parts, reason


def test_a_missing_part_in_the_middle() -> None:
    recording = wrpl.open(parts("gap"))
    assert recording.missing_parts == [1, 2]
    report = recording.reconstruct(world=True, views=True)
    assert not report.reached_end and not report.is_clean
    (gap,) = report.part_gaps
    assert (gap.from_part, gap.to_part, gap.last_ms, gap.next_ms) == (0, 3, 2000, 5000)
    first, second = report.players
    assert reason(report.world_at, 3_000) == "missing_part"
    assert reason(first.view_at, 3_000) == "missing_part"
    after = report.world_at(7_000)
    assert (after.scope, after.scope_part) == ("since_missing_part", 3)
    assert first.statistic_at("kills", 7_000).value == 3
    # It was a bot before the gap. After it, nothing is known, not even who has the slot.
    assert second.bot_flag_at(1_500).value is True
    assert reason(second.bot_flag_at, 7_000) == "missing_part"
    assert reason(report.player_at, 1, 7_000) == "missing_part"
    old, new = (v for v in report.vehicles if v.id.entity == 21 << 10)
    assert old.id != new.id and old.state_at(1_500) is not None and old.state_at(7_000) is None
    assert report.outcome.winner_gap == "not_recorded"


def test_a_result_row_says_why_it_has_no_player() -> None:
    recording = wrpl.open(parts("client"))
    rows = {
        "whole": recording.reconstruct(),
        "none": recording.reconstruct(timeline=False),
        "cut": recording.reconstruct(limits=wrpl.Limits(timeline_events=21)),
    }
    gaps = {
        name: [row.player_gap for row in report.results.rows]
        for name, report in rows.items()
        if report.results is not None
    }
    assert gaps == {
        "whole": [None, None, "no_single_player"],
        "none": ["not_requested"] * 3,
        "cut": ["player_records_truncated"] * 3,
    }
    assert rows["cut"].truncated == ["player_records"]


def test_a_missing_last_part() -> None:
    recording = wrpl.open(parts("demo")[0])
    # The header of a part does not say whether another one follows.
    assert recording.missing_parts == []
    report = recording.reconstruct(world=True)
    assert not report.reached_end and report.stop_reason == "missing_continuation"
    assert report.part_gaps == [] and report.results is None
    assert reason(report.world_at, 200_000) == "beyond_observed_time"


def test_a_seek_entry_is_partial() -> None:
    recording = wrpl.open(parts("seek"))
    assert [p.role for p in recording.parts][2] == "seek_snapshot"
    whole = recording.reconstruct(world=True)
    report = recording.reconstruct(world=True, views=True, seek_part=2)
    assert not whole.is_partial and report.is_partial and not report.is_clean
    assert (report.visited_parts, whole.visited_parts) == ([2, 3], [0, 1, 3])
    assert (report.final_world().scope, report.final_world().scope_part) == ("since_seek_entry", 2)
    assert reason(report.world_at, 20) == "before_entry"
    assert reason(report.players[0].statistic_at, "score", 20) == "missing_part"
    # The snapshot identifies no vehicle, which is no empty world.
    assert len(whole.vehicles) == 3 and len(report.vehicles) == 0
    assert report.issues["ecs_registry_before_entry"] == 2
    assert report.players[0].vehicle_at(33) is None
    assert reason(report.players[0].view_at, 33) == "no_vehicle"
    for part in (0, 1, 4):
        with pytest.raises(ValueError, match=f"part {part} is not a seek snapshot"):
            recording.reconstruct(seek_part=part)


def test_a_clock_that_goes_back() -> None:
    report = wrpl.open(parts("regression")).reconstruct(world=True, views=True)
    assert report.reached_end and not report.is_clean
    assert report.issues["clock_regression"] == 1
    (player,) = report.players
    kills = player.statistic("kills")
    # In packet order, with the recorded clocks.
    assert [(o.value, o.time_ms) for o in kills] == [(0, 1000), (1, 3000), (2, 2000)]
    assert reason(player.statistic_at, "kills", 2_500) == "untimed"
    assert reason(player.bot_flag_at, 2_500) == "untimed"
    for time_ms in (2_000, 2_500, 2_999):
        assert reason(report.world_at, time_ms) == "clock_regression"
        assert reason(report.resolve, time_ms) == "clock_regression"
    # Around these times there is a state again.
    assert (report.regressed_times, report.highest_ms) == ([range(2_000, 3_000)], report.end_ms)
    for time_ms, kill in ((1_999, 0), (3_000, 2)):
        assert player.statistic_at("kills", report.resolve(time_ms)).value == kill
    # A packet names one state.
    assert [player.statistic_at("kills", o.at).value for o in kills] == [0, 1, 2]
    assert report.world_at(kills[1].at).time_ms == 3_000


@pytest.mark.parametrize(
    ("lookup", "option"),
    [
        (lambda r: r.players, "timeline=True"),
        (lambda r: r.events, "timeline=True"),
        (lambda r: r.outcome, "timeline=True"),
        (lambda r: r.mission, "timeline=True"),
        (lambda r: r.projectiles, "timeline=True"),
        (lambda r: r.projectile(wrpl.ProjectileId(0, 0)), "timeline=True"),
        (lambda r: r.player_at(0, 0), "timeline=True"),
        (lambda r: r.vehicles[0].events, "timeline=True"),
        (lambda r: r.vehicles[0].track, "world=True"),
        (lambda r: r.vehicles[0].state_at(0), "world=True"),
        (lambda r: r.world_at(0), "world=True"),
        (lambda r: r.resolve(0), "world=True"),
        (lambda r: r.vehicles[0].views, "views=True"),
        (lambda r: r.vehicles[0].view_at(0), "views=True"),
        (lambda r: r.vehicles[0].turrets, "turrets=True"),
        (lambda r: r.vehicles[0].turrets_at(0), "turrets=True"),
        (lambda r: r.vehicles[0].history, "vehicle_states=True"),
    ],
)
def test_what_was_not_requested_is_no_empty_value(
    lookup: Callable[[wrpl.Report], object], option: str
) -> None:
    report = wrpl.open(parts("demo")).reconstruct(timeline=False)
    assert len(report.vehicles) == 6 and report.results is not None
    with pytest.raises(wrpl.NotRequestedError) as error:
        lookup(report)
    assert error.value.option == option and option in str(error.value)


def test_times_outside_the_recording(demo: wrpl.Report) -> None:
    player, vehicle = demo.players[0], demo.vehicles[0]
    # Only `resolve` needs a packet.
    assert reason(demo.resolve, 0) == "no_replay_time"
    assert demo.world_at(0).vehicles == [] and vehicle.state_at(0) is None
    assert player.vehicle_at(0) is None and reason(player.view_at, 0) == "no_vehicle"
    # After the end, players and views give the last value.
    assert reason(vehicle.state_at, 240_001) == "beyond_observed_time"
    assert player.statistic_at("score", 240_001) == player.statistic("score")[-1]
    assert vehicle.view_at(240_001) == vehicle.views[-1]


def test_personal_data_needs_a_request() -> None:
    report = wrpl.open(parts("demo")).reconstruct(world=True, views=True)
    player = report.players[0]
    with pytest.raises(wrpl.NotRequestedError, match="names=True"):
        _ = player.name
    chat = next(e.detail for e in report.events if e.kind == "chat")
    assert isinstance(chat, wrpl.ChatMessage)
    assert (chat.sender, chat.text, chat.text_bytes) == (None, None, 9)
    texts = [repr(o) for r in (report.events, report.players, player.history) for o in r]
    assert report.results is not None
    texts += [repr(report), repr(report.results), repr(report.outcome)]
    assert not any(private in text for text in texts for private in ("Ada", "Dana", "good luck"))
    # Accounts are in no object.
    names = {name for cls in map(wrpl.__dict__.get, wrpl.__all__) for name in dir(cls)}
    assert not any("account" in name or "session" in name for name in names)


@pytest.mark.parametrize(
    ("limits", "truncated"),
    [
        (wrpl.Limits(timeline_events=20), {"timeline"}),
        (wrpl.Limits(motion_samples=100), {"motion", "world"}),
        (wrpl.Limits(world_changes=50), {"world"}),
        (wrpl.Limits(views=100), {"views"}),
        (wrpl.Limits(projectile_samples=1), {"projectiles"}),
        (wrpl.Limits(mission_events=1), {"mission"}),
        (wrpl.Limits(retained_bytes=100_000), {"timeline", "motion", "world", "views"}),
        (wrpl.Limits(retained_bytes=0), {"timeline", "motion", "world", "views", "mission"}),
    ],
)
def test_a_limit_is_named(limits: wrpl.Limits, truncated: set[str]) -> None:
    recording = wrpl.open(parts("demo"))
    report = recording.reconstruct(world=True, views=True, limits=limits)
    assert truncated <= set(report.truncated)
    # The limit does not change what was read.
    assert report.is_clean and len(report.vehicles) == 6
    assert report.events.is_truncated == bool({"timeline", "event_details"} & {*report.truncated})
    # Without the launcher of a projectile, a hit can miss in a history.
    if truncated & {"timeline", "projectiles"} and len(report.players):
        assert report.players[0].history.is_truncated
    assert not report.vehicles.is_truncated
    tracks = [v.track.is_truncated for v in report.vehicles]
    assert set(tracks) == {"motion" in truncated}
    if "world" in truncated:
        assert reason(report.world_at, 240_000) == "not_retained"
    if "timeline" in truncated and len(report.players):
        assert reason(report.players[0].bot_flag_at, 240_000) == "timeline_ended"


def test_a_limit_without_a_partial_result() -> None:
    recording = wrpl.open(parts("demo"))
    with pytest.raises(wrpl.LimitError):
        recording.reconstruct(limits=wrpl.Limits(entities=2))
    with pytest.raises(ValueError, match="can be 0"):
        wrpl.Limits(timeline_events=0)
    with pytest.raises(OverflowError):
        wrpl.Limits(views=-1)
