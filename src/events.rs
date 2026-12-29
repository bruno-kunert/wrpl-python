//! Gameplay events and what they record.

use std::sync::Arc;

use pyo3::BoundObject;
use pyo3::prelude::*;
use wr::timeline as tl;
use wr::timeline::GameplayKind as G;
use wr::wrpl::damage_model::PartHp;
use wr::{EventKind as E, combat::CombatKind};
use wrpl_reconstruct as wr;

use crate::names::{self, Name, OTHER};
use crate::report::Inner;
use crate::values::{Packet, Vector, VehicleId, record, repr, text};

record! {
    /// A vehicle as a message names it.
    Target {
        vehicle: Option<VehicleId>,
        /// Why there is no `vehicle`, for example `"no_unit"` or `"removed"`.
        gap: Option<&'static str>,
        /// The slot that owns the vehicle, by its own claim. -1 is a recorded "no owner".
        /// It does not prove who controlled the vehicle.
        owner_slot: Option<i32>,
        /// The full ECS ID, if the message has it.
        entity: Option<u32>,
        /// The unit reference, if the message has it instead.
        unit_reference: Option<u16>,
    }
}

impl From<tl::UnitTarget> for Target {
    fn from(target: tl::UnitTarget) -> Self {
        Self {
            vehicle: target.episode().map(Into::into),
            gap: target.resolved.err().map(Name::name),
            owner_slot: target.owner_slot,
            entity: None,
            unit_reference: Some(target.raw),
        }
    }
}

impl From<tl::EntityTarget> for Target {
    fn from(target: tl::EntityTarget) -> Self {
        Self {
            vehicle: target.episode().map(Into::into),
            gap: target.resolved.err().map(Name::name),
            owner_slot: target.owner_slot,
            entity: Some(target.entity.0),
            unit_reference: None,
        }
    }
}

record! {
    /// A kill message.
    Kill {
        /// The slot that gets the credit, not the owner of `offender`. A negative one
        /// names no player.
        credited_slot: Option<i32>,
        offender: Option<Target>,
        victim: Option<Target>,
        /// Usually -1.
        victim_slot_hint: Option<i32>,
        /// Codes without known names.
        projectile_kind: Option<u8>,
        death_reason: Option<i32>,
        offender_model: Option<String>,
        projectile_name: Option<String>,
        /// Only of a victim that is no unit.
        victim_name: Option<String>,
    }
}

record! {
    /// A HUD award notice. The units of `stage`, `wp` and `exp` are not established.
    Award {
        slot: Option<i32>,
        award: Option<String>,
        stage: Option<i32>,
        wp: Option<i32>,
        exp: Option<i32>,
    }
}

record! {
    /// A notice of severe or critical damage. No health update.
    DamageNotice {
        victim: Option<Target>,
        credited_slot: Option<i32>,
        offender: Option<Target>,
        offender_model: Option<String>,
    }
}

record! {
    /// The recorded health of a part before and after. Each side is the inclusive range
    /// of the values that the record admits. 65535 is full.
    PartHealth {
        part: u16,
        before: (u16, u16),
        after: (u16, u16),
    }
}

fn parts(changes: &[tl::PartChange]) -> Vec<PartHealth> {
    let range = |hp: PartHp| (*hp.hp_range().start(), *hp.hp_range().end());
    let part = |change: &tl::PartChange| PartHealth {
        part: change.part,
        before: range(change.before),
        after: range(change.after),
    };
    changes.iter().map(part).collect()
}

record! {
    /// The start of a gun's round.
    RoundStart {
        /// m/s.
        horizontal_speed: f32,
        /// m/s, positive upwards.
        vertical_speed: f32,
        /// World `y` in metres, not the height above the ground.
        altitude: f32,
    }
}

record! {
    /// What a hit message says about the flight of its projectile. Unchecked recorded
    /// values. The exact place and velocity of an impact are not recorded.
    HitFlight {
        /// Whether only the explosion reached the victim. `False` is a direct hit.
        is_explosion: Option<bool>,
        /// Unit vector in world axes. In a direct hit it can have a part of the
        /// victim's motion in it.
        direction: Vector,
        /// m/s at the hit.
        speed: Option<f32>,
        /// Straight distance in metres from the launch to the hit or explosion. Neither
        /// the length of the path nor the distance between the vehicles.
        distance_from_launch: Option<f32>,
        /// `None` unless the projectile is known to be a gun's round.
        start: Option<RoundStart>,
    }
}

record! {
    /// The decoded part of a hit.
    HitDetail {
        /// The mission time of the hit, within about 1 ms of the packet clock.
        mission_seconds: f32,
        /// The full ECS ID of a projectile, or the number of a gun's round.
        projectile_uid: u32,
        /// World metres. The place of an explosion. For a direct hit the last simulated
        /// place of the projectile before it, not the impact.
        position: Vector,
        flight: HitFlight,
        part_count: u16,
        /// Parts that the records show to have lost health.
        parts_reduced: u16,
        parts_zeroed: u16,
        /// Handle of the ammunition, valid within the recording. Not in a `client_hit`.
        props: Option<u32>,
        /// Place in the weapon list of `spawner`. Not in a `client_hit`.
        weapon_position: Option<u32>,
        /// `"offender"` or `"victim"`, the side of the recording client, or `"unset_N"`.
        /// Only in a `client_hit`.
        role: Option<String>,
    }
}

record! {
    /// A hit context. Not every hit has one.
    Hit {
        victim: Target,
        /// The two references are not in a `client_hit`.
        offender: Option<Target>,
        /// The firing source.
        spawner: Option<Target>,
        /// `None` if the message does not hold it or it does not decode.
        detail: Option<HitDetail>,
        /// The parts that lost health. Empty although `detail` counts some, if
        /// `Report.truncated` has `"event_details"`.
        parts: Vec<PartHealth>,
    }
}

fn vector([x, y, z]: [f32; 3]) -> Vector {
    (x, y, z)
}

impl From<tl::HitFlight> for HitFlight {
    fn from(flight: tl::HitFlight) -> Self {
        Self {
            is_explosion: flight.is_explosion,
            direction: vector(flight.direction),
            speed: flight.speed,
            distance_from_launch: flight.distance_from_launch,
            start: flight.start.map(|start| RoundStart {
                horizontal_speed: start.horizontal_speed,
                vertical_speed: start.vertical_speed,
                altitude: start.altitude,
            }),
        }
    }
}

impl From<&tl::Hit> for Hit {
    fn from(hit: &tl::Hit) -> Self {
        Self {
            victim: hit.victim.into(),
            offender: hit.offender.map(Into::into),
            spawner: hit.spawner.map(Into::into),
            detail: hit.detail.map(|d| HitDetail {
                mission_seconds: d.mission_seconds,
                projectile_uid: d.projectile_uid,
                position: vector(d.position),
                flight: d.flight.into(),
                part_count: d.part_count,
                parts_reduced: d.parts_reduced,
                parts_zeroed: d.parts_zeroed,
                props: Some(d.props),
                weapon_position: Some(d.weapon.0),
                role: None,
            }),
            parts: parts(&hit.parts),
        }
    }
}

impl From<&tl::ClientHit> for Hit {
    fn from(hit: &tl::ClientHit) -> Self {
        Self {
            victim: hit.recipient.into(),
            offender: None,
            spawner: None,
            detail: hit.detail.map(|d| HitDetail {
                mission_seconds: d.mission_seconds,
                projectile_uid: d.projectile_uid,
                position: vector(d.position),
                flight: d.flight.into(),
                part_count: d.part_count,
                parts_reduced: d.parts_reduced,
                parts_zeroed: d.parts_zeroed,
                props: None,
                weapon_position: None,
                role: Some(names::damage_role(d.role)),
            }),
            parts: parts(&hit.parts),
        }
    }
}

record! {
    /// A part was destroyed.
    PartKilled {
        target: Target,
        part: i16,
        global_part: i16,
    }
}

record! {
    /// A part got a new target health.
    PartRestored {
        target: Target,
        part: i16,
        global_part: i16,
        /// The target itself, no difference.
        target_relative_hp: f32,
    }
}

record! {
    /// A respawn message.
    Respawn {
        target: Target,
        /// World metres.
        position: Option<Vector>,
        in_air: Option<bool>,
        spawn_base: Option<i32>,
        spawn_area: Option<i32>,
    }
}

record! {
    /// A chat message.
    ChatMessage {
        /// Without a known meaning.
        code: u8,
        /// `None` without `reconstruct(names=True)`.
        sender: Option<String>,
        /// `None` without `reconstruct(chat=True)`.
        text: Option<String>,
        /// Length of the recorded text in bytes.
        text_bytes: usize,
    }
}

record! {
    /// The recorded name of a slot is new or has changed.
    PlayerIdentified {
        slot: u16,
        /// `None` without `reconstruct(names=True)`.
        name: Option<String>,
        /// Another account than before has the slot.
        replaced: bool,
    }
}

record! {
    /// The game's bot flag of a slot is new or has changed. No permanent property of an
    /// account.
    BotFlag {
        slot: u16,
        is_bot: bool,
    }
}

record! {
    /// A death notification. An aircraft can get several for one death.
    DeathNotice {
        target: Target,
    }
}

record! {
    /// The difference between two recorded health snapshots.
    HealthChange {
        target: Target,
        unit_version: u8,
        part_count: u16,
        /// Numbers of parts.
        lowered: u16,
        raised: u16,
        zeroed: u16,
        left_zero: u16,
        state_changed: u16,
        /// The lowered and raised parts. Empty although some are counted, if
        /// `Report.truncated` has `"event_details"`.
        parts: Vec<PartHealth>,
    }
}

record! {
    /// A counter differs from the snapshot before.
    StatisticChange {
        slot: u16,
        statistic: &'static str,
        before: i32,
        after: i32,
    }
}

record! {
    /// An entity turned out to be a vehicle.
    VehicleIdentified {
        vehicle: VehicleId,
        owner_slot: Option<i32>,
    }
}

record! {
    /// The state of a vehicle was observed, or the vehicle left the recording with it.
    VehicleStatus {
        vehicle: VehicleId,
        /// `"alive"`, `"ready_to_die"`, `"dead"`, `"destroyed"`, `"exploded"` or
        /// `"unknown_N"`. For `vehicle_removed` it is `"alive"`, `"dead"` or `"no_state"`.
        state: String,
        owner_slot: Option<i32>,
    }
}

record! {
    /// The vehicle's claim about its owner is new or has changed.
    OwnerClaim {
        vehicle: VehicleId,
        owner_slot: Option<i32>,
        is_owner_current: Option<bool>,
    }
}

record! {
    /// A player's reference to a vehicle.
    VehicleReference {
        slot: u16,
        /// The full ECS ID. `None` if the reference names no vehicle.
        entity: Option<u32>,
        /// `None` if the entity is not there.
        vehicle: Option<VehicleId>,
        owner_slot: Option<i32>,
    }
}

/// The names of `wrpl-export`.
fn kind_name(kind: &G) -> &'static str {
    match kind {
        G::Kill(_) => "kill",
        G::Award(_) => "award",
        G::SevereDamage(_) => "severe_damage",
        G::CriticalDamage(_) => "critical_damage",
        G::Hit(_) => "hit",
        G::ClientHit(_) => "client_hit",
        G::PartKilled { .. } => "part_killed",
        G::PartRestored { .. } => "part_restored",
        G::UnitRespawned(_) => "unit_respawned",
        G::Chat(_) => "chat",
        G::PlayerIdentified { .. } => "player_identified",
        G::BotFlag { .. } => "bot_flag",
        G::UnitDead { .. } => "unit_dead",
        G::DamageChanged(_) => "damage_changed",
        G::StatChanged { .. } => "stat_changed",
        G::Lifecycle { event, .. } => match event {
            E::VehicleIdentified(_) => "vehicle_identified",
            E::OwnerClaimChanged { .. } => "owner_claim_changed",
            E::OwnedUnitObserved { .. } => "owned_unit_observed",
            E::OwnedUnitBound { .. } => "owned_unit_bound",
            E::UnitStatusObserved { .. } => "unit_status_observed",
            E::VehicleDied { .. } => "vehicle_died",
            E::VehicleRevived { .. } => "vehicle_revived",
            E::VehicleRemoved { .. } => "vehicle_removed",
            _ => OTHER,
        },
        _ => OTHER,
    }
}

fn detail(py: Python<'_>, inner: &Inner, kind: &G) -> PyResult<Option<Py<PyAny>>> {
    fn object<'py, T: IntoPyObject<'py>>(py: Python<'py>, value: T) -> PyResult<Option<Py<PyAny>>> {
        let value = value.into_pyobject(py).map_err(Into::into)?;
        Ok(Some(value.into_any().unbind()))
    }
    let optional = |bytes: &Option<Box<[u8]>>| bytes.as_deref().map(text);
    let notice = |notice: &tl::DamageNotice| DamageNotice {
        victim: notice.victim.map(Into::into),
        credited_slot: notice.offender_player,
        offender: notice.offender.map(Into::into),
        offender_model: optional(&notice.offender_vehicle),
    };
    match kind {
        G::Kill(k) => object(
            py,
            Kill {
                credited_slot: k.offender_player,
                offender: k.offender.map(Into::into),
                victim: k.victim.map(Into::into),
                victim_slot_hint: k.victim_player_hint,
                projectile_kind: k.projectile_kind,
                death_reason: k.death_reason,
                offender_model: optional(&k.offender_vehicle),
                projectile_name: optional(&k.projectile_name),
                victim_name: optional(&k.victim_name),
            },
        ),
        G::Award(a) => object(
            py,
            Award {
                slot: a.player,
                award: optional(&a.award),
                stage: a.stage,
                wp: a.wp,
                exp: a.exp,
            },
        ),
        G::SevereDamage(d) | G::CriticalDamage(d) => object(py, notice(d)),
        G::Hit(hit) => object(py, Hit::from(hit)),
        G::ClientHit(hit) => object(py, Hit::from(hit)),
        &G::PartKilled {
            target,
            part_id,
            global_part_id,
        } => object(
            py,
            PartKilled {
                target: target.into(),
                part: part_id,
                global_part: global_part_id,
            },
        ),
        &G::PartRestored {
            target,
            part_id,
            global_part_id,
            target_relative_hp,
        } => object(
            py,
            PartRestored {
                target: target.into(),
                part: part_id,
                global_part: global_part_id,
                target_relative_hp,
            },
        ),
        G::UnitRespawned(r) => object(
            py,
            Respawn {
                target: r.target.into(),
                position: r.position.map(vector),
                in_air: r.in_air,
                spawn_base: r.spawn_base,
                spawn_area: r.spawn_area,
            },
        ),
        G::Chat(c) => object(
            py,
            ChatMessage {
                code: c.code,
                sender: inner.names.then(|| text(&c.sender)),
                text: inner.chat.then(|| text(&c.text)),
                text_bytes: c.text.len(),
            },
        ),
        G::PlayerIdentified {
            slot,
            name,
            replaced,
        } => object(
            py,
            PlayerIdentified {
                slot: slot.0,
                name: inner.names.then(|| text(name)),
                replaced: *replaced,
            },
        ),
        &G::BotFlag { slot, is_bot } => object(
            py,
            BotFlag {
                slot: slot.0,
                is_bot,
            },
        ),
        &G::UnitDead { target } => object(
            py,
            DeathNotice {
                target: target.into(),
            },
        ),
        G::DamageChanged(d) => object(
            py,
            HealthChange {
                target: d.target.into(),
                unit_version: d.unit_version,
                part_count: d.part_count,
                lowered: d.lowered,
                raised: d.raised,
                zeroed: d.zeroed,
                left_zero: d.left_zero,
                state_changed: d.state_changed,
                parts: parts(&d.parts),
            },
        ),
        &G::StatChanged {
            slot,
            stat,
            before,
            after,
        } => object(
            py,
            StatisticChange {
                slot: slot.0,
                statistic: stat.name(),
                before,
                after,
            },
        ),
        &G::Lifecycle { event, owner_slot } => {
            let status = |vehicle: wr::Episode, state| VehicleStatus {
                vehicle: vehicle.into(),
                state,
                owner_slot,
            };
            match event {
                E::VehicleIdentified(vehicle) => object(
                    py,
                    VehicleIdentified {
                        vehicle: vehicle.into(),
                        owner_slot,
                    },
                ),
                E::UnitStatusObserved { episode, state }
                | E::VehicleDied { episode, state }
                | E::VehicleRevived { episode, state } => {
                    object(py, status(episode, names::unit_state(state)))
                }
                E::VehicleRemoved { episode, state } => {
                    object(py, status(episode, state.name().into()))
                }
                E::OwnerClaimChanged {
                    episode,
                    owner_slot,
                    current,
                } => object(
                    py,
                    OwnerClaim {
                        vehicle: episode.into(),
                        owner_slot,
                        is_owner_current: current,
                    },
                ),
                E::OwnedUnitObserved {
                    slot,
                    entity,
                    episode,
                } => object(
                    py,
                    VehicleReference {
                        slot: slot.0,
                        entity: (entity.0 != 0).then_some(entity.0),
                        vehicle: episode.map(Into::into),
                        owner_slot,
                    },
                ),
                E::OwnedUnitBound { slot, episode } => object(
                    py,
                    VehicleReference {
                        slot: slot.0,
                        entity: Some(episode.entity.0),
                        vehicle: Some(episode.into()),
                        owner_slot,
                    },
                ),
                // The timeline does not list the others.
                _ => Ok(None),
            }
        }
        _ => Ok(None),
    }
}

/// Where an event is in the shared report.
#[derive(Clone, Copy)]
enum Place {
    Timeline(usize),
    History { player: usize, entry: usize },
}

/// One recorded gameplay message, or a change between two recorded states.
#[pyclass(frozen, module = "wrpl")]
pub struct Event {
    inner: Arc<Inner>,
    place: Place,
}

impl Event {
    pub fn in_timeline(inner: Arc<Inner>, index: usize) -> Self {
        let place = Place::Timeline(index);
        Self { inner, place }
    }

    /// The source of an entry in a player's history.
    pub fn in_history(inner: Arc<Inner>, player: usize, entry: usize) -> Self {
        let place = Place::History { player, entry };
        Self { inner, place }
    }

    fn get(&self) -> &tl::GameplayEvent {
        match self.place {
            Place::Timeline(index) => &self.inner.timeline()[index],
            Place::History { player, entry } => {
                match self.inner.players()[player].history[entry].source.kind {
                    CombatKind::Gameplay(event) => event,
                    // `Inner::history` has only places of events.
                    _ => unreachable!("a place that is no event"),
                }
            }
        }
    }
}

#[pymethods]
impl Event {
    /// Says what `detail` holds, for example `"kill"`, `"hit"` or `"vehicle_died"`.
    #[getter]
    fn kind(&self) -> &'static str {
        kind_name(&self.get().kind)
    }

    /// What the message records. `None` for a kind that this version does not know.
    #[getter]
    fn detail(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        detail(py, &self.inner, &self.get().kind)
    }

    #[getter]
    fn at(&self) -> Packet {
        self.get().at.into()
    }

    /// The packet clock of `at`.
    #[getter]
    fn time_ms(&self) -> Option<u32> {
        self.get().time_ms()
    }

    /// `"observed"` for a message, `"reconstructed"` for a difference of two states.
    #[getter]
    fn provenance(&self) -> &'static str {
        self.get().provenance.name()
    }

    /// The index of the packet with an identical earlier message at the same time.
    /// Leave such events out when you count.
    #[getter]
    fn repeat_of(&self) -> Option<u64> {
        self.get().repeat_of
    }

    /// The vehicles that the message names and that are known, victims first. A hit can
    /// come from a projectile of another vehicle, which only `Player.history` shows.
    #[getter]
    fn vehicles(&self) -> Vec<VehicleId> {
        self.get().kind.episodes().map(Into::into).collect()
    }

    /// The slots that it names, and those that own its vehicles.
    #[getter]
    fn slots(&self) -> Vec<u16> {
        self.get().kind.player_slots().map(|slot| slot.0).collect()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        let other = other.cast::<Self>();
        other.is_ok_and(|other| std::ptr::eq(self.get(), other.get().get()))
    }

    fn __hash__(&self) -> usize {
        std::ptr::from_ref(self.get()).addr()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["kind", "time_ms", "detail"])
    }
}
