//! Projectiles with their recorded trajectories.

use std::sync::Arc;

use pyo3::prelude::*;
use wr::projectiles as pr;
use wrpl_reconstruct as wr;

use crate::events::Target;
use crate::names::Name;
use crate::records::{List, Records};
use crate::report::Inner;
use crate::values::{Packet, ProjectileId, Quaternion, Vector, record, repr, vector};

record! {
    /// The weapon of a vehicle that launched a projectile. No turret slot.
    Weapon {
        /// The game's weapon class.
        trigger: u16,
        /// The game's name of `trigger`, for example `"aam"` or `"guided bombs"`.
        trigger_name: String,
        /// Place among the vehicle's weapons of this class.
        index: u16,
    }
}

record! {
    /// The state in the message that created a projectile, one simulation step after the
    /// launch.
    ProjectileCreation {
        at: Packet,
        /// The simulation time of the state.
        seconds: f32,
        /// World metres, `y` up.
        position: Vector,
        /// Quaternion `(x, y, z, w)` from body to world, `+x` forward.
        orientation: Quaternion,
        /// Metres per second in world axes.
        velocity: Vector,
    }
}

record! {
    /// The target as the guidance estimates it. The recording does not say which vehicle it
    /// is, and the estimate can be kilometres from every one.
    GuidanceTarget {
        /// World metres.
        position: Vector,
        /// Metres per second in world axes.
        velocity: Vector,
    }
}

record! {
    /// One recorded state of a projectile. Mines have only the position.
    ProjectileSample {
        at: Packet,
        /// The packet clock of `at`.
        time_ms: Option<u32>,
        /// Simulation tick of 1/48 s. It orders samples more finely than the packet clock.
        tick: Option<i32>,
        /// World metres, `y` up.
        position: Vector,
        /// Quaternion `(x, y, z, w)` from body to world, `+x` forward.
        orientation: Option<Quaternion>,
        /// Metres per second in world axes.
        velocity: Option<Vector>,
        /// Seconds since the guidance lost its track. 0 while it tracks.
        lost_seconds: Option<f32>,
        target: Option<GuidanceTarget>,
    }
}

impl From<&pr::ProjectileSample> for ProjectileSample {
    fn from(sample: &pr::ProjectileSample) -> Self {
        let motion = sample.motion;
        Self {
            at: sample.at.into(),
            time_ms: wr::replay_time(sample.at),
            tick: motion.map(|m| m.tick),
            position: vector(sample.position),
            orientation: motion.map(|m| m.orientation.quaternion().into()),
            velocity: motion.map(|m| vector(m.velocity)),
            lost_seconds: motion.and_then(|m| m.lost_seconds),
            target: motion.and_then(|m| m.target).map(|target| GuidanceTarget {
                position: vector(target.position),
                velocity: vector(target.velocity),
            }),
        }
    }
}

record! {
    /// An explosion message that names a projectile. Only server recordings have any.
    ProjectileExplosion {
        at: Packet,
        /// World metres.
        position: Vector,
    }
}

/// A missile, rocket, bomb, mine, torpedo or dropped store from its creation to its removal.
/// Rounds of guns are not among them.
#[pyclass(frozen, module = "wrpl")]
pub struct Projectile {
    pub inner: Arc<Inner>,
    pub index: usize,
}

impl Projectile {
    fn get(&self) -> &pr::Projectile {
        &self.inner.projectiles()[self.index]
    }
}

#[pymethods]
impl Projectile {
    #[getter]
    fn id(&self) -> ProjectileId {
        self.get().episode.into()
    }

    /// `"rocket"` for missiles, rockets and launched countermeasures, `"bomb"` for bombs and
    /// mines, `"torpedo"`, `"payload"` for example for a fuel tank, or `"jettisoned"`.
    #[getter]
    fn kind(&self) -> &'static str {
        self.get().class.name()
    }

    /// The type of the guidance, for example `"radar"` or `"optical"`, which includes
    /// infrared. `None` for an unguided projectile.
    #[getter]
    fn guidance(&self) -> Option<&'static str> {
        self.get().guidance.map(Name::name)
    }

    #[getter]
    fn weapon(&self) -> Weapon {
        let weapon = self.get().weapon;
        let name = wr::wrpl::weapon::trigger_name(weapon.trigger());
        Weapon {
            trigger: weapon.trigger(),
            trigger_name: name.unwrap_or_default().into_owned(),
            index: weapon.index(),
        }
    }

    /// Handle of the ammunition, as `HitDetail.props`. The recording does not name it.
    #[getter]
    fn props(&self) -> u32 {
        self.get().props
    }

    /// The vehicle that launched it, with its owner at that time.
    #[getter]
    fn launcher(&self) -> Target {
        let projectile = self.get();
        let vehicle = projectile.launcher_episode;
        Target {
            vehicle: vehicle.ok().map(Into::into),
            gap: vehicle.err().map(Name::name),
            owner_slot: projectile.launcher_slot,
            entity: Some(projectile.launcher.0),
            unit_reference: None,
        }
    }

    #[getter]
    fn created(&self) -> ProjectileCreation {
        let created = self.get().created;
        ProjectileCreation {
            at: created.at.into(),
            seconds: created.seconds,
            position: vector(created.position),
            orientation: created.orientation.into(),
            velocity: vector(created.velocity),
        }
    }

    /// The recorded trajectory in packet order. Only guided projectiles, mines and operated
    /// bombs have one.
    #[getter]
    fn samples(&self) -> Records {
        Records::new(&self.inner, List::ProjectileSamples(self.index))
    }

    /// Almost always at most one.
    #[getter]
    fn explosions(&self) -> Vec<ProjectileExplosion> {
        let explosions = self.get().explosions.iter();
        let explosion = |explosion: &pr::ProjectileExplosion| ProjectileExplosion {
            at: explosion.at.into(),
            position: vector(explosion.position),
        };
        explosions.map(explosion).collect()
    }

    /// The packet in which it left the recording. By itself, that does not say how the flight
    /// ended.
    #[getter]
    fn removed(&self) -> Option<Packet> {
        self.get().removed.map(Into::into)
    }

    /// `"explosion"` if a message names one, `"removal"` if none does, or `"open"` if no
    /// end was recorded, also because of a missing part. In client recordings `"removal"` also
    /// after a hit.
    #[getter]
    fn end(&self) -> &'static str {
        self.get().end().name()
    }

    /// The longest time between two records from the creation to the end. `None` without
    /// samples, without a clock or if some are omitted.
    #[getter]
    fn longest_gap_ms(&self) -> Option<u32> {
        self.get().longest_gap_ms()
    }

    /// Records of this projectile that a limit left out.
    #[getter]
    fn omitted(&self) -> u64 {
        self.get().omitted
    }

    /// The events of kind `"hit"` that name the projectile and its ammunition, without
    /// repeats. No message links a kill or a death to a projectile. Hits of a client recording
    /// of kind `"client_hit"` name no ammunition and are not here.
    #[getter]
    fn hits(&self) -> Records {
        let events = self.inner.timeline();
        let hits = self.inner.combat().hits_of(self.get());
        let places = hits.filter_map(|(hit, _)| {
            let packet = hit.at.stream_packet_index;
            let first = events.partition_point(|event| event.at.stream_packet_index < packet);
            let place = events[first..].iter().position(|e| std::ptr::eq(e, hit));
            place.map(|place| first + place)
        });
        Records::new(&self.inner, List::ProjectileHits(places.collect()))
    }

    /// Whether `hits` can lack some, because of a limit or a missing part.
    #[getter]
    fn hits_incomplete(&self) -> bool {
        self.inner.combat().hits_incomplete(self.get())
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        let other = other.cast::<Self>().map(Bound::get);
        other.is_ok_and(|o| Arc::ptr_eq(&self.inner, &o.inner) && self.index == o.index)
    }

    fn __hash__(&self) -> usize {
        std::ptr::from_ref(self.get()).addr()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["id", "kind", "guidance", "end"])
    }
}
