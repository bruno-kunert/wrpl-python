//! Recorded turret angles of ground vehicles and ships.

use wr::weapons::{TurretAngles as Angles, VehicleWeapons, ViewGap};
use wrpl_reconstruct as wr;

use crate::names::Name;
use crate::report::Inner;
use crate::values::{Quaternion, Vector, record, vector};

/// The `unit_type` of tanks. Only the mount of their slot 0 is known, the hull.
const TANK: u8 = 3;

record! {
    /// Angles relative to the mount of a turret, and their direction in the world.
    TurretAngles {
        /// Positive from the mount's `+x` towards its `-z`.
        yaw_degrees: f32,
        /// Positive towards the mount's `+y`.
        elevation_degrees: f32,
        /// Unit vector in world axes, for the hull of the same record. `None` unless the
        /// mount is known, which is only slot 0 of a tank. The place of the muzzle is not
        /// recorded.
        direction: Option<Vector>,
    }
}

record! {
    /// One turret slot of a record. Neither the aim of the player, which is `View.aim`, nor
    /// the heading of the vehicle.
    Turret {
        /// Index of the turret in the vehicle. Several weapons can share one. The recording
        /// does not name it.
        slot: usize,
        /// Where the turret points, in steps of 1.42 degrees towards 0.
        current: TurretAngles,
        /// Where it is being driven to, in steps of 0.0055 degrees. While it still turns, at
        /// most about half a second ahead of `current`, so not the final aim.
        commanded: TurretAngles,
    }
}

record! {
    /// The turrets of a vehicle in one motion record.
    TurretState {
        /// As `MotionSample.carrier`.
        carrier: &'static str,
        /// Quaternion `(x, y, z, w)` of the hull from body to world, `+x` forward.
        hull: Option<Quaternion>,
        /// By slot. `None` is a slot without angles.
        turrets: Vec<Option<Turret>>,
    }
}

impl TurretState {
    pub fn new(inner: &Inner, vehicle: &VehicleWeapons, state: &wr::weapons::TurretState) -> Self {
        let info = inner.report().vehicle(vehicle.episode);
        let is_tank = info.is_some_and(|info| info.unit_type == Some(TANK));
        let hull = state.hull.map(|hull| hull.quaternion());
        let turrets = vehicle.turrets(state).iter().enumerate();
        let turrets = turrets.map(|(slot, turret)| {
            let mount = hull.filter(|_| is_tank && slot == 0);
            let angles = |angles: Angles| TurretAngles {
                yaw_degrees: angles.yaw_degrees,
                elevation_degrees: angles.elevation_degrees,
                direction: mount.map(|mount| vector(angles.direction(mount))),
            };
            turret.map(|turret| Turret {
                slot,
                current: angles(turret.current()),
                commanded: angles(turret.commanded()),
            })
        });
        Self {
            carrier: state.source.name(),
            hull: hull.map(Into::into),
            turrets: turrets.collect(),
        }
    }
}

/// The latest turrets of a vehicle up to a moment. The library gives no reason if there are
/// none, but the same limits hold for views, which `Request` therefore always adds.
pub fn turrets_at(
    inner: &Inner,
    episode: wr::Episode,
    at: wr::Moment,
) -> Result<wr::Observation<TurretState>, ViewGap> {
    let report = inner.report();
    let weapons = report.weapons.as_ref().ok_or(ViewGap::NotRequested)?;
    let vehicle = weapons.vehicle(episode);
    if let Some(vehicle) = vehicle
        && let Some(state) = vehicle.at(at)
    {
        return Ok(state.map(|state| TurretState::new(inner, vehicle, &state)));
    }
    let limit = |episode| report.view_at(episode, at).err();
    // An entity that is never there, but for which the same parts are missing.
    let nobody = wr::Episode {
        entity: wr::wrpl::ecs::EntityId(0),
        ..episode
    };
    let removed = vehicle.and_then(|vehicle| vehicle.removed);
    let gap = limit(episode).filter(|gap| match gap {
        ViewGap::NotObserved => false,
        // It can also be only a view that has no clock.
        ViewGap::Untimed => {
            limit(nobody) == Some(ViewGap::Untimed)
                || removed.is_some_and(|at| wr::replay_time(at).is_none())
        }
        _ => true,
    });
    if let Some(gap) = gap {
        return Err(gap);
    }
    // Without a limit on the vehicle, only a record without a clock leaves a time open.
    let first = vehicle.and_then(|vehicle| vehicle.states.first());
    Err(match (first, at) {
        (Some(first), wr::Moment::Time(time)) if first.time_ms().is_none_or(|ms| ms <= time) => {
            ViewGap::Untimed
        }
        _ => ViewGap::NotObserved,
    })
}
