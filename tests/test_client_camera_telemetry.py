"""Client camera and aircraft cockpit telemetry bindings on synthetic recordings."""

from __future__ import annotations

import gc
import math

import pytest

import wrpl
from conftest import parts


def test_disabled_by_default_preserves_031_behavior() -> None:
    rec = wrpl.open(parts("client_flight"))
    rep = rec.reconstruct()
    with pytest.raises(wrpl.NotRequestedError) as cam_exc:
        _ = rep.client_camera
    assert cam_exc.value.option == "client_camera=True"
    with pytest.raises(wrpl.NotRequestedError):
        rep.client_camera_at(300)
    with pytest.raises(wrpl.NotRequestedError) as tel_exc:
        _ = rep.telemetry
    assert tel_exc.value.option == "telemetry=True"
    with pytest.raises(wrpl.NotRequestedError):
        rep.telemetry_at(300)
    assert "client_camera" not in rep.truncated
    assert "telemetry" not in rep.truncated
    assert "client_camera_decode" not in rep.issues
    assert "telemetry_decode" not in rep.issues


def test_server_recording_has_no_client_camera_or_telemetry() -> None:
    rep = wrpl.open(parts("demo")).reconstruct(client_camera=True, telemetry=True)
    assert len(rep.client_camera.samples) == 0
    assert len(rep.client_camera.local_players) == 0
    assert len(rep.telemetry.samples) == 0
    assert rep.telemetry.observed_channels() == frozenset()
    with pytest.raises(wrpl.UnavailableError) as cam_gap:
        rep.client_camera_at(60_000)
    assert cam_gap.value.reason == "not_observed"
    with pytest.raises(wrpl.UnavailableError) as tel_gap:
        rep.telemetry_at(60_000)
    assert tel_gap.value.reason == "not_observed"


def test_client_camera_references_modes_and_safe_world_position() -> None:
    rep = wrpl.open(parts("client_flight")).reconstruct(world=True, client_camera=True)
    cam = rep.client_camera
    assert cam.decode_errors == 1
    assert rep.issues["client_camera_decode"] == 1
    assert not cam.is_truncated
    assert cam.omitted == 0
    assert cam.ended is None

    # Local-player binding
    assert len(cam.local_players) == 1
    lp = cam.local_players[0].value
    assert isinstance(lp, wrpl.LocalPlayerBinding)
    assert lp.player_slot == 3
    assert lp.unit_index == 7
    assert lp.raw_player_no == 3
    assert lp.raw_unit_index == 7

    # Mode changes include 0xFFFFFFFF clear sentinel -> None
    modes = [(m.time_ms, m.value) for m in cam.mode_changes]
    assert modes == [(250, 4), (710, 12), (950, None), (1230, 2)]
    assert cam.mode_at(300).value == 4
    assert cam.mode_at(750).value == 12
    assert cam.mode_at(1000).value is None
    assert cam.mode_at(1250).value == 2

    # 9 valid camera samples covering all reference transitions
    samples = list(cam.samples)
    assert len(samples) == 9
    kinds = [s.value.reference.kind for s in samples]
    assert kinds == [
        "unavailable",  # 150 ms pre-spawn
        "hero",  # 300 ms hero 1 alive
        "attached",  # 720 ms attached to live hero vehicle
        "attached",  # 750 ms guided missile live
        "attached_unresolved",  # 850 ms missile destroyed (non-zero entity)
        "attached_unresolved",  # 900 ms zero entity
        "hero_non_alive",  # 1050 ms hero 1 dead
        "hero",  # 1250 ms reused EntityId -> distinct hero 2 episode
        "unavailable",  # 1300 ms omitted flag_6
    ]

    # Pre-spawn refuses world_position
    hero1 = rep.vehicles[0].id
    hero2 = rep.vehicles[1].id
    assert hero1.entity == hero2.entity
    assert hero1 != hero2
    assert samples[0].value.reference_episode is None
    assert samples[0].value.world_position(hero1, (100.0, 1200.0, -50.0)) is None

    # Alive hero 1: basis vectors, FOV, world_position
    s1 = samples[1].value
    assert s1.rotation == (0.0, 0.0, 0.0, 1.0)
    assert s1.forward == (0.0, 0.0, 1.0)
    assert s1.up == (0.0, 1.0, 0.0)
    assert s1.right == (1.0, 0.0, 0.0)
    assert s1.fov_degrees is not None and math.isclose(s1.fov_degrees, 90.0, abs_tol=1e-3)
    assert s1.aim_direction == (0.0, 0.0, 1.0)
    assert s1.world_offset == (2.0, 4.0, -18.0)
    assert s1.local_offset == (-18.0, 4.0, 2.0)
    assert s1.camera_index == 4
    assert s1.reference.target == hero1
    assert s1.reference.active_episode == hero1
    assert s1.reference_episode == hero1
    assert s1.world_position(hero1, (100.0, 1200.0, -50.0)) == (102.0, 1204.0, -68.0)
    # Wrong episode, cross-type ProjectileId/EpisodeId, or non-finite reference position -> None
    assert s1.world_position(hero2, (100.0, 1200.0, -50.0)) is None
    assert (
        s1.world_position(
            wrpl.ProjectileId(hero1.entity, hero1.first_packet), (100.0, 1200.0, -50.0)
        )
        is None
    )
    assert (
        s1.world_position(wrpl.EpisodeId(hero1.entity, hero1.first_packet), (100.0, 1200.0, -50.0))
        is None
    )
    assert s1.world_position(hero1, (math.nan, 0.0, 0.0)) is None
    with pytest.raises(TypeError):
        s1.world_position("not-an-id", (0.0, 0.0, 0.0))  # type: ignore[arg-type]

    # Vehicle attachment returns VehicleId and rejects ProjectileId / EpisodeId
    s_veh_att = samples[2].value
    assert s_veh_att.reference.kind == "attached"
    assert isinstance(s_veh_att.reference.target, wrpl.VehicleId)
    assert s_veh_att.reference.target == hero1
    assert s_veh_att.reference_episode == hero1
    assert s_veh_att.world_position(hero1, (100.0, 1200.0, -50.0)) == (101.0, 1202.0, -55.0)
    assert (
        s_veh_att.world_position(
            wrpl.ProjectileId(hero1.entity, hero1.first_packet), (100.0, 1200.0, -50.0)
        )
        is None
    )
    assert (
        s_veh_att.world_position(
            wrpl.EpisodeId(hero1.entity, hero1.first_packet), (100.0, 1200.0, -50.0)
        )
        is None
    )

    # Projectile attachment returns ProjectileId and works with world_position
    s_proj = samples[3].value
    proj = rep.projectiles[1]
    assert s_proj.reference.kind == "attached"
    assert isinstance(s_proj.reference.target, wrpl.ProjectileId)
    assert s_proj.reference.target == proj.id
    assert s_proj.reference.active_episode == proj.id
    assert s_proj.reference_episode == proj.id
    assert s_proj.world_position(proj.id, (120.0, 1200.0, -40.0)) == (120.0, 1201.5, -46.0)
    # Cross-type VehicleId or EpisodeId with the same raw entity/packet is rejected
    assert (
        s_proj.world_position(
            wrpl.VehicleId(proj.id.entity, proj.id.first_packet), (120.0, 1200.0, -40.0)
        )
        is None
    )
    assert (
        s_proj.world_position(
            wrpl.EpisodeId(proj.id.entity, proj.id.first_packet), (120.0, 1200.0, -40.0)
        )
        is None
    )

    # Destroyed missile & zero entity stay attached_unresolved
    assert samples[4].value.reference.entity == proj.id.entity
    assert samples[4].value.reference.active_episode is None
    assert samples[4].value.world_position(proj.id, (120.0, 1200.0, -40.0)) is None
    assert samples[5].value.reference.entity is None

    # Dead hero -> hero_non_alive, refuses world_position
    s_dead = samples[6].value
    assert s_dead.reference.kind == "hero_non_alive"
    assert s_dead.reference.target == hero1
    assert s_dead.reference.state == "dead"
    assert s_dead.reference.active_episode is None
    assert s_dead.reference_episode is None
    assert s_dead.world_position(hero1, (100.0, 1200.0, -50.0)) is None

    # Reused wire EntityId resolves to hero2 and rejects hero1
    s_hero2 = samples[7].value
    assert s_hero2.reference.target == hero2
    assert s_hero2.world_position(hero1, (0.0, 500.0, 0.0)) is None
    assert s_hero2.world_position(hero2, (0.0, 500.0, 0.0)) == (1.0, 502.0, -15.0)

    # Omitted flag_6 -> unavailable
    assert samples[8].value.reference.kind == "unavailable"
    assert samples[8].value.world_position(hero2, (0.0, 500.0, 0.0)) is None

    # Lookup by time, Packet, Moment, and AfterEnd
    at300 = rep.client_camera_at(300)
    assert at300 == cam.at(300)
    assert at300 == cam.at(samples[1].at)
    assert at300 == cam.at(wrpl.Moment(samples[1].at.index))
    with pytest.raises(wrpl.UnavailableError) as before_exc:
        cam.at(100)
    assert before_exc.value.reason == "not_observed"
    with pytest.raises(wrpl.UnavailableError) as after_exc:
        cam.at(2000)
    assert after_exc.value.reason == "after_end"


def test_telemetry_typed_channels_zero_suppression_and_per_vehicle() -> None:
    rep = wrpl.open(parts("client_flight")).reconstruct(telemetry=True)
    tel = rep.telemetry
    assert tel.decode_errors == 1
    assert rep.issues["telemetry_decode"] == 1
    assert not tel.is_truncated
    assert len(tel.samples) == 3

    hero1 = rep.vehicles[0].id
    hero2 = rep.vehicles[1].id

    # Sample 0: rich analog cockpit channels + raw unknown channel 515
    s0 = tel.samples[0].value
    assert s0.vehicle == hero1
    assert math.isclose(s0.ias_mps or 0.0, 210.5, rel_tol=1e-6)
    assert math.isclose(s0.mach or 0.0, 0.68, rel_tol=1e-5)
    assert math.isclose(s0.vertical_speed_mps or 0.0, 18.2, rel_tol=1e-5)
    assert math.isclose(s0.cockpit_altimeter or 0.0, 1245.0, rel_tol=1e-6)
    assert math.isclose(s0.cockpit_altimeter_mod_10k or 0.0, 1245.0, rel_tol=1e-6)
    assert math.isclose(s0.cockpit_radio_altimeter or 0.0, 1180.0, rel_tol=1e-6)
    assert math.isclose(s0.compass_degrees or 0.0, 42.5, rel_tol=1e-6)
    assert math.isclose(s0.horizon_pitch_degrees or 0.0, -6.2, rel_tol=1e-5)
    assert math.isclose(s0.horizon_roll_degrees or 0.0, 15.0, rel_tol=1e-6)
    assert math.isclose(s0.slip_degrees or 0.0, -0.4, rel_tol=1e-5)
    assert math.isclose(s0.turn_rate_rad_s or 0.0, 0.08, rel_tol=1e-5)
    assert math.isclose(s0.normal_g or 0.0, 1.35, rel_tol=1e-5)
    assert math.isclose(s0.normal_g_min or 0.0, 0.85, rel_tol=1e-5)
    assert math.isclose(s0.normal_g_max or 0.0, 2.40, rel_tol=1e-5)
    assert math.isclose(s0.aoa_degrees or 0.0, 4.1, rel_tol=1e-5)
    assert math.isclose(s0.fuel_kg or 0.0, 1420.0, rel_tol=1e-6)
    assert math.isclose(s0.throttle(0) or 0.0, 1.1, rel_tol=1e-5)
    assert math.isclose(s0.throttle(1) or 0.0, 1.05, rel_tol=1e-5)
    assert s0.throttle(2) is None
    assert s0.throttle(99) is None
    assert math.isclose(s0.rpm(0) or 0.0, 13200.0, rel_tol=1e-6)
    assert math.isclose(s0.rpm(1) or 0.0, 13150.0, rel_tol=1e-6)
    assert math.isclose(s0.oil_temperature_c(0) or 0.0, 82.5, rel_tol=1e-6)
    assert math.isclose(s0.coolant_or_exhaust_temperature_c(0) or 0.0, 740.0, rel_tol=1e-6)
    assert math.isclose(s0.fuel_flow_kg_per_min(0) or 0.0, 62.5, rel_tol=1e-6)
    assert math.isclose(s0.stick_elevator or 0.0, 0.15, rel_tol=1e-5)
    assert math.isclose(s0.stick_ailerons or 0.0, -0.25, rel_tol=1e-5)
    assert math.isclose(s0.pedals or 0.0, 0.05, rel_tol=1e-5)
    assert s0.gear == 1.0
    assert s0.flaps == 0.5
    assert s0.airbrake == 0.25
    assert s0.wing_sweep == 0.75
    assert math.isclose(s0.canopy or 0.0, 0.1, rel_tol=1e-5)
    assert s0.ammo_counter(0) == 180.0
    assert s0.ammo_counter(1) == -1.0
    assert s0.ammo_counter(2) is None
    assert s0.ammo_counter(20) is None
    # Unconfirmed channel 515 is preserved raw and returns None from classification
    assert s0.get(515) == 77.25
    assert s0.channel(515) is None
    assert wrpl.TelemetryChannel.from_index(515) is None
    assert wrpl.TelemetryChannel.from_index(wrpl.TelemetryChannel.INDICATED_AIRSPEED) == (
        wrpl.TelemetryChannel.from_index(0)
    )
    ch_rpm1 = wrpl.TelemetryChannel.from_index(wrpl.TelemetryChannel.ENGINE_RPM_0 + 1)
    assert ch_rpm1 is not None and ch_rpm1.kind == "engine_rpm" and ch_rpm1.slot == 1
    assert len(s0.entries) == 34

    # Sample 1: omitted channels stay None (NEVER fabricated as 0.0)
    s1 = tel.samples[1].value
    assert s1.gear is None
    assert s1.flaps is None
    assert s1.airbrake is None
    assert s1.fuel_kg is None
    assert s1.get(wrpl.TelemetryChannel.LANDING_GEAR) is None

    # Per-vehicle filtering and observed channels stay separate across reused EntityId
    v1_samples = tel.for_vehicle(hero1)
    v2_samples = tel.for_vehicle(hero2)
    assert len(v1_samples) == 2
    assert len(v2_samples) == 1
    ch_v1 = tel.observed_channels_for_vehicle(hero1)
    ch_v2 = tel.observed_channels_for_vehicle(hero2)
    assert wrpl.TelemetryChannel.INDICATED_AIRSPEED in ch_v1
    assert wrpl.TelemetryChannel.INDICATED_AIRSPEED not in ch_v2
    assert ch_v2 == frozenset(
        {wrpl.TelemetryChannel.ENGINE_THROTTLE_0, wrpl.TelemetryChannel.ENGINE_RPM_0}
    )
    assert ch_v1 | ch_v2 == tel.observed_channels()

    # Lookups at time, Packet, Moment, and AfterEnd
    assert rep.telemetry_at(550).value == s1
    assert tel.at(tel.samples[2].at).value.vehicle == hero2
    with pytest.raises(wrpl.UnavailableError) as after_exc:
        rep.telemetry_at(2000)
    assert after_exc.value.reason == "after_end"


def test_clock_regression_and_missing_parts() -> None:
    # Clock regression (regressed range: 2000..3000)
    reg = wrpl.open(parts("client_flight_clock")).reconstruct(client_camera=True, telemetry=True)
    assert reg.regressed_times == [range(2000, 3000)]
    assert reg.client_camera_at(1500).time_ms == 1000
    assert reg.telemetry_at(1500).value.ias_mps == 100.0
    for t in (2000, 2500, 2999):
        with pytest.raises(wrpl.UnavailableError) as c_exc:
            reg.client_camera_at(t)
        assert c_exc.value.reason == "untimed"
        with pytest.raises(wrpl.UnavailableError) as m_exc:
            reg.client_camera.mode_at(t)
        assert m_exc.value.reason == "untimed"
        with pytest.raises(wrpl.UnavailableError) as t_exc:
            reg.telemetry_at(t)
        assert t_exc.value.reason == "untimed"
    # Packet lookup always works even inside the regressed step
    regressed_sample = reg.telemetry.samples[2]
    assert regressed_sample.time_ms == 2000
    assert reg.telemetry_at(regressed_sample.at).value.ias_mps == 175.0
    assert reg.telemetry_at(4000).value.ias_mps == 200.0

    # Missing part (part 0 -> part 2, skipping part 1)
    gapped = wrpl.open(parts("client_flight_gaps")).reconstruct(client_camera=True, telemetry=True)
    assert len(gapped.part_gaps) == 1
    assert gapped.client_camera_at(250).time_ms == 200
    assert gapped.telemetry_at(250).value.ias_mps == 120.0
    for t in (400, 650):
        with pytest.raises(wrpl.UnavailableError) as c_exc:
            gapped.client_camera_at(t)
        assert c_exc.value.reason == "missing_part"
        with pytest.raises(wrpl.UnavailableError) as t_exc:
            gapped.telemetry_at(t)
        assert t_exc.value.reason == "missing_part"
    assert gapped.client_camera_at(700).time_ms == 700
    assert gapped.telemetry_at(700).value.ias_mps == 190.0


def test_limits_truncation_and_shared_lifetime() -> None:
    with pytest.raises(ValueError, match="only retained_bytes can be 0"):
        wrpl.Limits(client_camera_samples=0)
    with pytest.raises(ValueError, match="only retained_bytes can be 0"):
        wrpl.Limits(telemetry_samples=0)

    limits = wrpl.Limits(client_camera_samples=2, telemetry_samples=1)
    assert limits.client_camera_samples == 2
    assert limits.telemetry_samples == 1
    rep = wrpl.open(parts("client_flight")).reconstruct(
        client_camera=True, telemetry=True, limits=limits
    )
    assert "client_camera" in rep.truncated
    assert "telemetry" in rep.truncated
    assert rep.client_camera.is_truncated
    assert rep.client_camera.samples.is_truncated
    assert rep.client_camera.omitted > 0
    assert rep.client_camera.ended is not None
    assert rep.telemetry.is_truncated
    assert rep.telemetry.samples.is_truncated
    assert len(rep.telemetry.samples) == 1
    assert rep.telemetry.omitted == 2
    with pytest.raises(wrpl.UnavailableError) as ended_exc:
        rep.telemetry_at(600)
    assert ended_exc.value.reason == "ended"

    # Shared report ownership: handles stay valid after report is deleted; copied values do not
    # pin the report in memory.
    rep2 = wrpl.open(parts("client_flight")).reconstruct(client_camera=True, telemetry=True)
    cam = rep2.client_camera
    tel = rep2.telemetry
    sample_cam = cam.samples[1].value
    sample_tel = tel.samples[0].value
    del rep2
    gc.collect()
    assert len(cam.samples) == 9
    assert len(tel.samples) == 3
    assert sample_cam.fov_degrees is not None
    assert sample_tel.ias_mps is not None


def test_attached_projectile_not_mislabeled_as_vehicle_when_unavailable() -> None:
    full = wrpl.open(parts("client_flight")).reconstruct(client_camera=True)
    hero1 = full.vehicles[0].id
    missile = full.projectiles[1].id
    expected_ep = wrpl.EpisodeId(missile.entity, missile.first_packet)

    # 1) timeline=False: projectiles are not retained.
    #    - Vehicle attachment STILL resolves to VehicleId (vehicles are always tracked).
    #    - Projectile attachment MUST return generic EpisodeId, NEVER VehicleId.
    no_tl = wrpl.open(parts("client_flight")).reconstruct(timeline=False, client_camera=True)
    veh_att = no_tl.client_camera.samples[2].value
    assert veh_att.reference.kind == "attached"
    assert isinstance(veh_att.reference.target, wrpl.VehicleId)
    assert veh_att.reference.target == hero1
    assert veh_att.reference_episode == hero1

    proj_att = no_tl.client_camera.samples[3].value
    assert proj_att.reference.kind == "attached"
    assert isinstance(proj_att.reference.target, wrpl.EpisodeId)
    assert not isinstance(proj_att.reference.target, wrpl.VehicleId)
    assert proj_att.reference.target == expected_ep
    assert proj_att.reference.active_episode == expected_ep
    assert proj_att.reference_episode == expected_ep
    assert proj_att.world_position(expected_ep, (120.0, 1200.0, -40.0)) == (120.0, 1201.5, -46.0)
    assert (
        proj_att.world_position(
            wrpl.VehicleId(missile.entity, missile.first_packet), (120.0, 1200.0, -40.0)
        )
        is None
    )
    assert proj_att.world_position(missile, (120.0, 1200.0, -40.0)) is None

    # 2) timeline=True with projectile history truncated before MISSILE:
    #    MISSILE is omitted from Report.projectiles -> generic EpisodeId, NEVER VehicleId.
    trunc = wrpl.open(parts("client_flight")).reconstruct(
        client_camera=True,
        limits=wrpl.Limits(projectile_samples=1),
    )
    assert "projectiles" in trunc.truncated
    assert len(trunc.projectiles) == 1
    assert trunc.projectiles[0].id != missile
    veh_att_t = trunc.client_camera.samples[2].value
    assert isinstance(veh_att_t.reference.target, wrpl.VehicleId)
    assert veh_att_t.reference.target == hero1
    proj_att_t = trunc.client_camera.samples[3].value
    assert proj_att_t.reference.kind == "attached"
    assert isinstance(proj_att_t.reference.target, wrpl.EpisodeId)
    assert proj_att_t.reference.target == expected_ep
    assert proj_att_t.reference.active_episode == expected_ep
    assert proj_att_t.reference_episode == expected_ep
    assert proj_att_t.world_position(expected_ep, (120.0, 1200.0, -40.0)) == (120.0, 1201.5, -46.0)
    assert (
        proj_att_t.world_position(
            wrpl.VehicleId(missile.entity, missile.first_packet), (120.0, 1200.0, -40.0)
        )
        is None
    )
    assert proj_att_t.world_position(missile, (120.0, 1200.0, -40.0)) is None

    # 3) retained_bytes=0 truncates both client camera and telemetry and surfaces `ended`.
    zero_mem = wrpl.open(parts("client_flight")).reconstruct(
        client_camera=True,
        telemetry=True,
        limits=wrpl.Limits(retained_bytes=0),
    )
    assert "client_camera" in zero_mem.truncated
    assert "telemetry" in zero_mem.truncated
    assert len(zero_mem.client_camera.samples) == 0
    assert len(zero_mem.telemetry.samples) == 0
    with pytest.raises(wrpl.UnavailableError) as cam_end:
        zero_mem.client_camera_at(300)
    assert cam_end.value.reason == "ended"
    with pytest.raises(wrpl.UnavailableError) as tel_end:
        zero_mem.telemetry_at(300)
    assert tel_end.value.reason == "ended"

    # 4) Server seek entry: before-entry time is missing_part, after-end time is after_end.
    seek = wrpl.open(parts("seek")).reconstruct(seek_part=2, client_camera=True, telemetry=True)
    assert len(seek.client_camera.samples) == 0
    assert len(seek.telemetry.samples) == 0
    with pytest.raises(wrpl.UnavailableError) as seek_cam:
        seek.client_camera_at(0)
    assert seek_cam.value.reason == "missing_part"
    with pytest.raises(wrpl.UnavailableError) as seek_tel:
        seek.telemetry_at((seek.highest_ms or 0) + 10_000)
    assert seek_tel.value.reason == "after_end"
