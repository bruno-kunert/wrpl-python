//! Python bindings for `wrpl-reconstruct`.
//!
//! A [`report::Report`] shares one immutable reconstruction with every object made
//! from it. The objects hold a reference count and a place in its lists, so nothing is
//! converted before it is asked for, and an object stays valid after the report and
//! the recording are gone. All classes are frozen and hold no Python references that
//! could form a cycle.

use pyo3::prelude::*;

mod client_camera;
mod errors;
mod events;
mod mission;
mod names;
mod players;
mod projectiles;
mod recording;
mod records;
mod report;
mod telemetry;
mod turrets;
mod values;
mod vehicle_state;
mod vehicles;

#[pymodule]
mod _wrpl {
    #[pymodule_export]
    use crate::client_camera::{CameraReference, CameraSample, ClientCamera, LocalPlayerBinding};
    #[pymodule_export]
    use crate::events::{
        Award, BotFlag, ChatMessage, DamageNotice, DeathNotice, Event, HealthChange, Hit,
        HitDetail, HitFlight, Kill, OwnerClaim, PartHealth, PartKilled, PartRestored,
        PlayerIdentified, Respawn, RoundStart, StatisticChange, Target, VehicleIdentified,
        VehicleReference, VehicleStatus,
    };
    #[pymodule_export]
    use crate::mission::{
        Area, Capture, MatchState, Mission, MissionEvent, Objective, ObjectiveId, ObjectiveState,
        TeamState,
    };
    #[pymodule_export]
    use crate::players::{Player, PlayerEvent, PlayerVehicle};
    #[pymodule_export]
    use crate::projectiles::{
        GuidanceTarget, Projectile, ProjectileCreation, ProjectileExplosion, ProjectileSample,
        Weapon,
    };
    #[pymodule_export]
    use crate::recording::{Part, Recording, open};
    #[pymodule_export]
    use crate::records::Records;
    #[pymodule_export]
    use crate::report::{Limits, Outcome, PartGap, Report, ResultRow, Results};
    #[pymodule_export]
    use crate::telemetry::{AircraftTelemetry, TelemetryChannel, TelemetrySample};
    #[pymodule_export]
    use crate::turrets::{Turret, TurretAngles, TurretState};
    #[pymodule_export]
    use crate::values::{
        EpisodeId, Moment, Observation, Packet, PlayerId, ProjectileId, VehicleId,
    };
    #[pymodule_export]
    use crate::vehicle_state::{
        BurningPart, Countdown, Crew, CrewMember, Extinguisher, Extinguishing, Fire, Load, Loading,
        Repair, Replenishment, RestoredPart, Span, Stowage, StowagePlace, VehicleHistory,
        WeaponHistory,
    };
    #[pymodule_export]
    use crate::vehicles::{MotionSample, PlayerState, Vehicle, VehicleState, View, World};
}
