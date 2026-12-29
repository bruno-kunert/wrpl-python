"""Projectiles, on `data/combat`: an entity number of two missiles and a missing part."""

import copy
import pickle

import pytest

import wrpl
from conftest import parts


@pytest.fixture(scope="module")
def report() -> wrpl.Report:
    return wrpl.open(parts("combat")).reconstruct()


def test_a_missile_from_the_launch_to_the_explosion(report: wrpl.Report) -> None:
    missile = report.projectiles[0]
    assert (missile.kind, missile.guidance, missile.end) == ("rocket", "saclos", "explosion")
    weapon = missile.weapon
    assert (weapon.trigger, weapon.trigger_name, weapon.index) == (7, "atgm", 0)
    assert missile.props == 9
    tank = report.vehicles[0]
    launcher = missile.launcher
    assert (launcher.vehicle, launcher.gap, launcher.owner_slot) == (tank.id, None, 3)
    assert launcher.entity == tank.id.entity and launcher.unit_reference is None
    created = missile.created
    assert (created.at.time_ms, created.seconds, created.position) == (1_000, 1, (1, 2, 3))
    assert created.orientation == (0, 0, 0, 1) and created.velocity == (0, 0, 0)
    (explosion,) = missile.explosions
    assert (explosion.at.time_ms, explosion.position) == (1_100, (25, 50, -2))
    assert missile.removed is not None and missile.removed.time_ms == 1_110
    assert (missile.longest_gap_ms, missile.omitted) == (40, 0)


def test_samples(report: wrpl.Report) -> None:
    first, second = report.projectiles[0].samples
    assert (first.time_ms, first.at.time_ms, first.tick) == (1_040, 1_040, 50)
    assert first.position == (10, 50, -2) and first.orientation == (0, 0, 0, 1)
    assert first.velocity is not None and first.velocity[0] == pytest.approx(1000, abs=0.1)
    assert first.lost_seconds == 0.5 and first.target is None
    # An estimated place, which names no vehicle.
    assert second.target is not None and second.target.position == (7, 8, 9)
    assert not hasattr(second.target, "vehicle")


def test_hits_are_events_without_repeats(report: wrpl.Report, demo: wrpl.Report) -> None:
    missile, other = report.projectiles
    hits = [e for e in report.events if e.kind == "hit"]
    assert [h.repeat_of is None for h in hits] == [True, False]
    assert list(missile.hits) == hits[:1] and missile.hits[0] in set(report.events)
    detail = missile.hits[0].detail
    assert isinstance(detail, wrpl.Hit) and detail.detail is not None
    assert detail.detail.projectile_uid == missile.id.entity == other.id.entity
    assert len(other.hits) == 0
    # A part is missing here, and no part of the demo.
    assert missile.hits_incomplete and other.hits_incomplete
    assert len(demo.projectiles[0].hits) == 1 and not demo.projectiles[0].hits_incomplete


def test_a_number_that_is_used_again_is_another_projectile(report: wrpl.Report) -> None:
    first, second = report.projectiles
    assert first.id.entity == second.id.entity and first.id < second.id and first != second
    assert report.projectile(second.id) == second and hash(second) != hash(first)
    assert pickle.loads(pickle.dumps(first.id)) == copy.copy(first.id) == first.id
    # The same numbers for a vehicle are another identity.
    same = wrpl.VehicleId(first.id.entity, first.id.first_packet)
    assert same != first.id and repr(first.id) == f"<ProjectileId {same}>"
    with pytest.raises(KeyError):
        report.projectile(wrpl.ProjectileId(first.id.entity, 0))
    # Nothing is attached to it after the missing part, although a record has its number.
    assert (second.end, second.removed) == ("open", None)
    assert [s.time_ms for s in second.samples] == [1_240]
    assert report.issues["projectiles_unattached"] == 1


def test_a_limit_cuts_a_trajectory() -> None:
    recording = wrpl.open(parts("combat"))
    report = recording.reconstruct(limits=wrpl.Limits(projectile_samples=2))
    assert report.truncated == ["projectiles"] and report.projectiles.is_truncated
    (missile,) = report.projectiles
    # The end is known although the explosion is not kept.
    assert len(missile.samples) == 1 and missile.samples.is_truncated and missile.omitted == 2
    assert (missile.end, missile.explosions, missile.longest_gap_ms) == ("explosion", [], None)
