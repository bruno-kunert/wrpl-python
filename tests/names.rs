//! Each name in Python is that of its variant, and `docs/names.md` lists it.

use std::fmt::Debug;

use wrpl_reconstruct as wr;

#[path = "../src/names.rs"]
mod names;

use names::{Name, OTHER, damage_role, unit_state};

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
    use wr::players::{HistoryGap, VehicleGap};
    use wr::timeline::TargetGap;
    use wr::{AssociationGap, CutoffStatus, EntityGap, mission::OutcomeGap, weapons::ViewGap};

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
