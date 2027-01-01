//! Each name in Python is that of its variant, and `docs/names.md` lists it.

use std::fmt::Debug;

use wrpl_reconstruct as wr;

#[path = "../src/names.rs"]
mod names;

use names::{Name, OTHER, area_shape, damage_role, objective_status, phase, unit_state};

const DOCUMENTED: &str = include_str!("../docs/names.md");

/// `VehicleGap::NoReference` as `no_reference`, without named fields.
fn snake(variant: impl Debug) -> String {
    let text = format!("{variant:?}");
    let text = text.split(" {").next().unwrap();
    let mut name = String::new();
    for c in text.replace(['(', ')'], "").chars() {
        if c.is_ascii_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.push(c.to_ascii_lowercase());
    }
    name
}

fn check<T: Name + Debug + Copy>(prefix: &str, variants: &[T]) {
    for &variant in variants {
        let name = variant.name();
        assert_eq!(name, format!("{prefix}{}", snake(variant)));
        assert!(DOCUMENTED.contains(&format!("`{name}`")), "{name}");
    }
}

macro_rules! all {
    ($type:ident: $($variant:ident)*) => { &[$($type::$variant),*] };
}

#[test]
fn gaps() {
    use wr::client_camera::CameraGap;
    use wr::mission::{MissionGap, OutcomeGap};
    use wr::players::{HistoryGap, VehicleGap};
    use wr::telemetry::TelemetryGap;
    use wr::timeline::TargetGap;
    use wr::vehicle_state::StateGap;
    use wr::{AssociationGap, CutoffStatus, EntityGap, weapons::ViewGap};

    check(
        "",
        all!(CutoffStatus: ObservedPrefix IncludesUntimedPackets BeyondObservedTime NoReplayTime
            IncompleteTail ClockRegression BeforeEntry MissingPart NotRetained),
    );
    check(
        "",
        all!(HistoryGap: NotObserved TimelineEnded MissingPart Untimed Replaced),
    );
    check(
        "",
        all!(ViewGap: NotRequested NotObserved NoVehicle Removed Ended MissingPart Untimed),
    );
    check(
        "",
        all!(StateGap: NotObserved Removed Ended MissingPart AfterEnd Untimed),
    );
    check(
        "",
        all!(CameraGap: NotRequested NotObserved Ended MissingPart AfterEnd Untimed),
    );
    check(
        "",
        all!(TelemetryGap: NotRequested NotObserved Ended MissingPart AfterEnd Untimed),
    );
    check(
        "",
        all!(VehicleGap: NoReference Cleared NotLive OwnerNotConfirmed Removed Replaced MissingPart),
    );
    check(
        "",
        all!(TargetGap: NoUnit AlternateTable Unsupported Unbound Ambiguous BeforeEntry),
    );
    let entity: &[_] = all!(EntityGap: NotObserved Removed DifferentGeneration BeforeEntry);
    check("", entity);
    for gap in entity {
        let name = AssociationGap::EntityAtObservation(*gap).name();
        assert_eq!(name, format!("entity_at_observation_{}", gap.name()));
    }
    check(
        "",
        all!(AssociationGap: EpisodeEnded MissingUnitStorage MissingOwner DifferentOwner
            CurrentNotConfirmed),
    );
    check("", all!(OutcomeGap: NotRecorded Conflict));
    check(
        "",
        all!(MissionGap: NotObserved Ended MissingPart Replaced Untimed),
    );
}

#[test]
fn mission() {
    use wr::mission::{AirfieldPlace, AreaShape, ObjectiveClass, ObjectiveKind, SessionState};
    use wr::wrpl::reflection::ObjectiveStatus;

    check("", all!(ObjectiveClass: Zone Airfield Task));
    let area = || wr::mission::ZoneArea {
        index: 0,
        shapes: Vec::new(),
    };
    let place = AirfieldPlace::Areas;
    for (kind, name) in [
        (ObjectiveKind::CaptureZone(area()), "capture_zone"),
        (ObjectiveKind::BombingZone(area()), "bombing_zone"),
        (ObjectiveKind::OtherZone("ExitZone", area()), "exit_zone"),
        (ObjectiveKind::OtherZone("RearmZone", area()), "rearm_zone"),
        (
            ObjectiveKind::OtherZone("PickupZone", area()),
            "pickup_zone",
        ),
        (ObjectiveKind::OtherZone("NewZone", area()), OTHER),
        (ObjectiveKind::Airfield { name: None, place }, "airfield"),
    ] {
        assert_eq!(kind.name(), name);
        assert!(DOCUMENTED.contains(&format!("`{name}`")), "{name}");
    }
    let states: &[_] = all!(SessionState: HasLeft ReadyToStart InRespawn InFlight);
    let statuses: &[_] = all!(ObjectiveStatus: Reset Active Completed Failed);
    let shapes: &[_] = all!(AreaShape: Sphere Box Cylinder Point Polygon);
    let names = states.iter().map(|&s| (phase(s), snake(s)));
    let names = names.chain(statuses.iter().map(|&s| (objective_status(s), snake(s))));
    for (name, variant) in names.chain(shapes.iter().map(|&s| (area_shape(s), snake(s)))) {
        assert_eq!(name, variant);
        assert!(DOCUMENTED.contains(&format!("`{name}`")), "{name}");
    }
    assert_eq!(phase(SessionState::Other(9)), "other_9");
    assert_eq!(objective_status(ObjectiveStatus::Unknown(-1)), "unknown_-1");
    assert_eq!(area_shape(AreaShape::Unknown(9)), "unknown_9");
}

#[test]
fn projectiles() {
    use wr::projectiles::{GuidanceKind, ProjectileClass, ProjectileEnd};

    check(
        "",
        all!(ProjectileClass: Rocket Bomb Torpedo Payload Jettisoned),
    );
    check(
        "",
        all!(GuidanceKind: Optical OpticalFlow Laser Radar Sonar Sns Saclos Mclos),
    );
    check("", all!(ProjectileEnd: Explosion Removal Open));
    // The parser's names of the game's weapon classes are given as they are.
    let triggers = wr::wrpl::weapon::TRIGGERS;
    for name in triggers {
        assert!(DOCUMENTED.contains(&format!("`{name}`")), "{name}");
    }
}

#[test]
fn vehicle_states() {
    use wr::vehicle_state::{CountdownEnd, ReplenishmentKind};

    check(
        "",
        all!(ReplenishmentKind: Bullet SecondaryBullet Rocket SmokeGrenade Torpedo Bomb MachineGun
            CoaxialGun Mortar),
    );
    check("", all!(CountdownEnd: RanOut Paused Stopped Changed));
}

#[test]
fn client_camera_and_telemetry() {
    use wr::client_camera::CameraReference;
    use wr::wrpl::ecs::EntityId;
    use wr::wrpl::mpi::float_bank::FloatChannel;
    use wr::{Episode, UnitState};

    let ep = Episode {
        entity: EntityId(1),
        first_packet: 0,
    };
    for (reference, expected) in [
        (CameraReference::Hero(ep), "hero"),
        (
            CameraReference::HeroNonAlive {
                episode: ep,
                state: UnitState::Dead,
            },
            "hero_non_alive",
        ),
        (CameraReference::Attached(ep), "attached"),
        (
            CameraReference::AttachedUnresolved(None),
            "attached_unresolved",
        ),
        (CameraReference::Unavailable, "unavailable"),
    ] {
        assert_eq!(reference.name(), expected);
        assert!(DOCUMENTED.contains(&format!("`{expected}`")), "{expected}");
    }

    for (channel, expected) in [
        (FloatChannel::IndicatedAirspeed, "indicated_airspeed"),
        (FloatChannel::RudderPedal, "rudder_pedal"),
        (FloatChannel::ElevatorStick, "elevator_stick"),
        (FloatChannel::AileronStick, "aileron_stick"),
        (FloatChannel::VerticalSpeed, "vertical_speed"),
        (FloatChannel::AltimeterMod10k, "altimeter_mod_10k"),
        (FloatChannel::AltimeterMod1k, "altimeter_mod_1k"),
        (FloatChannel::Altimeter, "altimeter"),
        (FloatChannel::RadioAltimeter, "radio_altimeter"),
        (FloatChannel::HorizonRoll, "horizon_roll"),
        (FloatChannel::HorizonPitch, "horizon_pitch"),
        (FloatChannel::SlipIndicator, "slip_indicator"),
        (FloatChannel::TurnRate, "turn_rate"),
        (FloatChannel::CompassHeading, "compass_heading"),
        (FloatChannel::HostClockHour, "host_clock_hour"),
        (FloatChannel::HostClockMinute, "host_clock_minute"),
        (FloatChannel::HostClockSecond, "host_clock_second"),
        (FloatChannel::EngineRpm(0), "engine_rpm"),
        (
            FloatChannel::EngineOilTemperatureC(0),
            "engine_oil_temperature_c",
        ),
        (
            FloatChannel::EngineCoolantOrExhaustTemperatureC(0),
            "engine_coolant_or_exhaust_temperature_c",
        ),
        (FloatChannel::FuelMassKg, "fuel_mass_kg"),
        (
            FloatChannel::EngineFuelFlowKgPerMin(0),
            "engine_fuel_flow_kg_per_min",
        ),
        (FloatChannel::Airbrake, "airbrake"),
        (FloatChannel::LandingGear, "landing_gear"),
        (FloatChannel::Flaps, "flaps"),
        (FloatChannel::WingSweep, "wing_sweep"),
        (FloatChannel::ElevatorTrim, "elevator_trim"),
        (FloatChannel::EngineThrottle(0), "engine_throttle"),
        (FloatChannel::WeaponAmmoCounter(0), "weapon_ammo_counter"),
        (FloatChannel::Mach, "mach"),
        (FloatChannel::NormalLoadFactorG, "normal_load_factor_g"),
        (
            FloatChannel::NormalLoadFactorMinG,
            "normal_load_factor_min_g",
        ),
        (
            FloatChannel::NormalLoadFactorMaxG,
            "normal_load_factor_max_g",
        ),
        (FloatChannel::AngleOfAttackDeg, "angle_of_attack_deg"),
        (FloatChannel::Canopy, "canopy"),
    ] {
        assert_eq!(channel.name(), expected);
        assert!(DOCUMENTED.contains(&format!("`{expected}`")), "{expected}");
    }
}

#[test]
fn states() {
    use wr::players::Basis;
    use wr::stats::{ResultStatus, Stat};
    use wr::timeline::ClientDamageRole;
    use wr::wrpl::recording::{PartRole, PartTermination, StreamOutcome};
    use wr::{PositionFrame, Provenance, RemovalState, StateScope, UnitState};

    let (part, from_part, target_part, expected) = (0, 0, 0, 0);
    check(
        "",
        &[
            StateScope::FromStart,
            StateScope::SinceSeekEntry { anchor_part: 0 },
            StateScope::SinceMissingPart { part },
        ],
    );
    check(
        "",
        &[
            StreamOutcome::Completed,
            StreamOutcome::MissingStartPart { expected },
            StreamOutcome::MissingContinuation {
                from_part,
                target_part,
            },
            StreamOutcome::SeekSnapshotContinuation {
                from_part,
                target_part,
            },
            StreamOutcome::UnexpectedPartEof { part },
            StreamOutcome::ContinuationCycle {
                from_part,
                target_part,
            },
        ],
    );
    // Only for reading one part alone, which a report never does.
    let termination = PartTermination::EndMarker;
    let single = StreamOutcome::SinglePartCompleted { termination };
    assert_eq!(single.name(), "single_part_completed");
    check(
        "",
        all!(PartRole: Initial OrdinaryContinuation SeekSnapshot ClientOrUnclassified),
    );
    check("", all!(ResultStatus: Success Fail Other));
    check("", all!(RemovalState: Alive Dead NoState));
    check("", all!(Basis: Action Report State Transition Statistic));
    check("", all!(Provenance: Observed Reconstructed));
    check("", all!(PositionFrame: Absolute DatumRelativeHeight));
    check("", Stat::ALL);
    assert!(Stat::ALL.iter().all(|stat| stat.name() != OTHER));
    for state in all!(UnitState: Alive ReadyToDie Dead Destroyed Exploded) as &[_] {
        assert_eq!(unit_state(*state), snake(state));
    }
    assert_eq!(unit_state(UnitState::Unknown(7)), "unknown_7");
    for role in all!(ClientDamageRole: Offender Victim) as &[_] {
        assert_eq!(damage_role(*role), snake(role));
    }
    assert_eq!(damage_role(ClientDamageRole::Unset(2)), "unset_2");
}

#[test]
fn issues() {
    use wr::{Issue, timeline::TimelineIssue};

    check(
        "",
        all!(Issue: AfterPartBoundary ClockRegression UntimedStatePacket EcsDecode EcsConstruction
            EcsComponent MissingMessageClasses MpiEnvelope MpiDecode ReflectionDecode
            ReflectionReference AircraftDecode GroundDecode MissingGroundBase
            MissingGroundHeightDatum DuplicateEntityCreation ConcurrentEntityGenerations
            UnobservedRemoval EntityNotObserved EntityRemoved EntityGenerationMismatch
            MissingUnitIndex InvalidUnitIndex MalformedUnitIndex MalformedUnitType
            MalformedOwnerSlot MalformedOwnerCurrent MalformedUnitVersion ModelTooLong
            UnitIndexUnbound UnitIndexAmbiguous MissingUnitStorage UnknownOwnerSlot MissingOwner
            PlayerOwnerDisagrees PlayerCurrentNotConfirmed EntityBeforeEntry
            EcsRegistryBeforeEntry UnitIndexBeforeEntry GroundBaseBeforeEntry
            ReferenceIdentityBeforeEntry),
    );
    check(
        "timeline_",
        all!(TimelineIssue: MessageDecode HitContextDetail EcsMessageDecode DamageBaselineReset
            AccountChanged DamageWithoutEpisode PlayerRecordOmitted MessageLimit RepeatWindowFull
            DamageBaselineBudget PartChangesOmitted ChatDecode TextBudget),
    );
}
