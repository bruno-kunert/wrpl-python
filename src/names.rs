//! The names of the library's variants in Python.
//!
//! They are part of the interface of the package and listed in `docs/names.md`. The library
//! can add variants in a minor release. One that is not known here is [`OTHER`], or
//! `timeline_other`, and is never given the name of another one. The names are those of `wrpl-export`.

use wr::mission::OutcomeGap;
use wr::players::{Basis, HistoryGap, VehicleGap};
use wr::stats::{ResultStatus, Stat};
use wr::timeline::{ClientDamageRole, TargetGap, TimelineIssue};
use wr::weapons::ViewGap;
use wr::wrpl::recording::{PartRole, StreamOutcome};
use wr::{
    AssociationGap, CutoffStatus, EntityGap, GroundSource, Issue, Motion, PositionFrame,
    Provenance, RemovalState, StateScope, UnitState,
};
use wrpl_reconstruct as wr;

/// A variant that this version does not know.
pub const OTHER: &str = "other";

pub trait Name {
    fn name(self) -> &'static str;
}

impl Name for CutoffStatus {
    fn name(self) -> &'static str {
        match self {
            Self::ObservedPrefix => "observed_prefix",
            Self::IncludesUntimedPackets => "includes_untimed_packets",
            Self::BeyondObservedTime => "beyond_observed_time",
            Self::NoReplayTime => "no_replay_time",
            Self::IncompleteTail => "incomplete_tail",
            Self::ClockRegression => "clock_regression",
            Self::BeforeEntry => "before_entry",
            Self::MissingPart => "missing_part",
            Self::NotRetained => "not_retained",
            _ => OTHER,
        }
    }
}

impl Name for HistoryGap {
    fn name(self) -> &'static str {
        match self {
            Self::NotObserved => "not_observed",
            Self::TimelineEnded => "timeline_ended",
            Self::MissingPart => "missing_part",
            Self::Untimed => "untimed",
            Self::Replaced => "replaced",
            _ => OTHER,
        }
    }
}

impl Name for ViewGap {
    fn name(self) -> &'static str {
        match self {
            Self::NotRequested => "not_requested",
            Self::NotObserved => "not_observed",
            Self::NoVehicle => "no_vehicle",
            Self::Removed => "removed",
            Self::Ended => "ended",
            Self::MissingPart => "missing_part",
            Self::Untimed => "untimed",
            _ => OTHER,
        }
    }
}

impl Name for VehicleGap {
    fn name(self) -> &'static str {
        match self {
            Self::NoReference => "no_reference",
            Self::Cleared => "cleared",
            Self::NotLive => "not_live",
            Self::OwnerNotConfirmed => "owner_not_confirmed",
            Self::Removed => "removed",
            Self::Replaced => "replaced",
            Self::MissingPart => "missing_part",
            _ => OTHER,
        }
    }
}

impl Name for EntityGap {
    fn name(self) -> &'static str {
        match self {
            Self::NotObserved => "not_observed",
            Self::Removed => "removed",
            Self::DifferentGeneration => "different_generation",
            Self::BeforeEntry => "before_entry",
        }
    }
}

impl Name for TargetGap {
    fn name(self) -> &'static str {
        match self {
            Self::NoUnit => "no_unit",
            Self::AlternateTable => "alternate_table",
            Self::Unsupported => "unsupported",
            Self::Unbound => "unbound",
            Self::Ambiguous => "ambiguous",
            Self::BeforeEntry => "before_entry",
        }
    }
}

impl Name for AssociationGap {
    fn name(self) -> &'static str {
        match self {
            Self::EntityAtObservation(gap) => match gap {
                EntityGap::NotObserved => "entity_at_observation_not_observed",
                EntityGap::Removed => "entity_at_observation_removed",
                EntityGap::DifferentGeneration => "entity_at_observation_different_generation",
                EntityGap::BeforeEntry => "entity_at_observation_before_entry",
            },
            Self::EpisodeEnded => "episode_ended",
            Self::MissingUnitStorage => "missing_unit_storage",
            Self::MissingOwner => "missing_owner",
            Self::DifferentOwner => "different_owner",
            Self::CurrentNotConfirmed => "current_not_confirmed",
        }
    }
}

impl Name for OutcomeGap {
    fn name(self) -> &'static str {
        match self {
            Self::NotRecorded => "not_recorded",
            Self::Conflict => "conflict",
        }
    }
}

impl Name for StateScope {
    fn name(self) -> &'static str {
        match self {
            Self::FromStart => "from_start",
            Self::SinceSeekEntry { .. } => "since_seek_entry",
            Self::SinceMissingPart { .. } => "since_missing_part",
            _ => OTHER,
        }
    }
}

impl Name for StreamOutcome {
    fn name(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::SinglePartCompleted { .. } => "single_part_completed",
            Self::MissingStartPart { .. } => "missing_start_part",
            Self::MissingContinuation { .. } => "missing_continuation",
            Self::SeekSnapshotContinuation { .. } => "seek_snapshot_continuation",
            Self::UnexpectedPartEof { .. } => "unexpected_part_eof",
            Self::ContinuationCycle { .. } => "continuation_cycle",
            _ => OTHER,
        }
    }
}

impl Name for PartRole {
    fn name(self) -> &'static str {
        match self {
            Self::Initial => "initial",
            Self::OrdinaryContinuation => "ordinary_continuation",
            Self::SeekSnapshot => "seek_snapshot",
            Self::ClientOrUnclassified => "client_or_unclassified",
        }
    }
}

impl Name for ResultStatus {
    fn name(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Fail => "fail",
            Self::Other => "other",
        }
    }
}

impl Name for RemovalState {
    fn name(self) -> &'static str {
        match self {
            Self::Alive => "alive",
            Self::Dead => "dead",
            Self::NoState => "no_state",
        }
    }
}

impl Name for Basis {
    fn name(self) -> &'static str {
        match self {
            Self::Action => "action",
            Self::Report => "report",
            Self::State => "state",
            Self::Transition => "transition",
            Self::Statistic => "statistic",
        }
    }
}

impl Name for Provenance {
    fn name(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Reconstructed => "reconstructed",
        }
    }
}

impl Name for PositionFrame {
    fn name(self) -> &'static str {
        match self {
            Self::Absolute => "absolute",
            Self::DatumRelativeHeight => "datum_relative_height",
        }
    }
}

/// The carrier of the motion.
impl Name for &Motion {
    fn name(self) -> &'static str {
        match self {
            Motion::Aircraft(_) => "aircraft",
            Motion::Ground(ground) => match ground.source {
                GroundSource::F074 => "f074",
                GroundSource::F073 => "f073",
            },
        }
    }
}

// A further statistic needs a name.
const _: () = assert!(Stat::ALL.len() == 21);

impl Name for Stat {
    fn name(self) -> &'static str {
        match self {
            Self::Score => "score",
            Self::Kills => "kills",
            Self::TeamKills => "team_kills",
            Self::Deaths => "deaths",
            Self::GroundKills => "ground_kills",
            Self::HumanKills => "human_kills",
            Self::NavalKills => "naval_kills",
            Self::AiKills => "ai_kills",
            Self::AiGroundKills => "ai_ground_kills",
            Self::AiNavalKills => "ai_naval_kills",
            Self::Assists => "assists",
            Self::CaptureZone => "capture_zone",
            Self::DamageZone => "damage_zone",
            Self::DestroyZone => "destroy_zone",
            Self::SpawnScore => "spawn_score",
            Self::ScoutKills => "scout_kills",
            Self::AwardDamage => "award_damage",
            Self::AirSevereDamage => "air_severe_damage",
            Self::ShipSevereDamage => "ship_severe_damage",
            Self::MissileEvades => "missile_evades",
            Self::ShellInterceptions => "shell_interceptions",
            _ => OTHER,
        }
    }
}

impl Name for Issue {
    fn name(self) -> &'static str {
        match self {
            Self::AfterPartBoundary => "after_part_boundary",
            Self::ClockRegression => "clock_regression",
            Self::UntimedStatePacket => "untimed_state_packet",
            Self::EcsDecode => "ecs_decode",
            Self::EcsConstruction => "ecs_construction",
            Self::EcsComponent => "ecs_component",
            Self::MissingMessageClasses => "missing_message_classes",
            Self::MpiEnvelope => "mpi_envelope",
            Self::MpiDecode => "mpi_decode",
            Self::ReflectionDecode => "reflection_decode",
            Self::ReflectionReference => "reflection_reference",
            Self::AircraftDecode => "aircraft_decode",
            Self::GroundDecode => "ground_decode",
            Self::MissingGroundBase => "missing_ground_base",
            Self::MissingGroundHeightDatum => "missing_ground_height_datum",
            Self::DuplicateEntityCreation => "duplicate_entity_creation",
            Self::ConcurrentEntityGenerations => "concurrent_entity_generations",
            Self::UnobservedRemoval => "unobserved_removal",
            Self::EntityNotObserved => "entity_not_observed",
            Self::EntityRemoved => "entity_removed",
            Self::EntityGenerationMismatch => "entity_generation_mismatch",
            Self::MissingUnitIndex => "missing_unit_index",
            Self::InvalidUnitIndex => "invalid_unit_index",
            Self::MalformedUnitIndex => "malformed_unit_index",
            Self::MalformedUnitType => "malformed_unit_type",
            Self::MalformedOwnerSlot => "malformed_owner_slot",
            Self::MalformedOwnerCurrent => "malformed_owner_current",
            Self::MalformedUnitVersion => "malformed_unit_version",
            Self::ModelTooLong => "model_too_long",
            Self::UnitIndexUnbound => "unit_index_unbound",
            Self::UnitIndexAmbiguous => "unit_index_ambiguous",
            Self::MissingUnitStorage => "missing_unit_storage",
            Self::UnknownOwnerSlot => "unknown_owner_slot",
            Self::MissingOwner => "missing_owner",
            Self::PlayerOwnerDisagrees => "player_owner_disagrees",
            Self::PlayerCurrentNotConfirmed => "player_current_not_confirmed",
            Self::EntityBeforeEntry => "entity_before_entry",
            Self::EcsRegistryBeforeEntry => "ecs_registry_before_entry",
            Self::UnitIndexBeforeEntry => "unit_index_before_entry",
            Self::GroundBaseBeforeEntry => "ground_base_before_entry",
            Self::ReferenceIdentityBeforeEntry => "reference_identity_before_entry",
            _ => OTHER,
        }
    }
}

impl Name for TimelineIssue {
    fn name(self) -> &'static str {
        match self {
            Self::MessageDecode => "timeline_message_decode",
            Self::HitContextDetail => "timeline_hit_context_detail",
            Self::EcsMessageDecode => "timeline_ecs_message_decode",
            Self::DamageBaselineReset => "timeline_damage_baseline_reset",
            Self::AccountChanged => "timeline_account_changed",
            Self::DamageWithoutEpisode => "timeline_damage_without_episode",
            Self::PlayerRecordOmitted => "timeline_player_record_omitted",
            Self::MessageLimit => "timeline_message_limit",
            Self::RepeatWindowFull => "timeline_repeat_window_full",
            Self::DamageBaselineBudget => "timeline_damage_baseline_budget",
            Self::PartChangesOmitted => "timeline_part_changes_omitted",
            Self::ChatDecode => "timeline_chat_decode",
            Self::TextBudget => "timeline_text_budget",
            _ => "timeline_other",
        }
    }
}

/// `unknown_N` keeps a recorded value without a known meaning.
pub fn unit_state(state: UnitState) -> String {
    match state {
        UnitState::Alive => "alive".into(),
        UnitState::ReadyToDie => "ready_to_die".into(),
        UnitState::Dead => "dead".into(),
        UnitState::Destroyed => "destroyed".into(),
        UnitState::Exploded => "exploded".into(),
        UnitState::Unknown(value) => format!("unknown_{value}"),
    }
}

/// `unset_N` keeps a recorded value that names no side.
pub fn damage_role(role: ClientDamageRole) -> String {
    match role {
        ClientDamageRole::Offender => "offender".into(),
        ClientDamageRole::Victim => "victim".into(),
        ClientDamageRole::Unset(value) => format!("unset_{value}"),
    }
}
