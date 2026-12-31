//! Recorded rounds, loading, repairs, replenishment, crew, healing, fires, extinguishers and
//! stowages of vehicles.

use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;

use pyo3::IntoPyObjectExt;
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use wr::vehicle_state as vs;
use wr::wrpl::ecs::{AmmoStowageAmount, AmmoStowageSlot};
use wr::wrpl::reflection;
use wrpl_reconstruct as wr;

use crate::errors;
use crate::names::Name;
use crate::records::{List, Records};
use crate::report::Inner;
use crate::values::{Observation, Packet, VehicleId, moment, record, repr, time};

/// A value that was recorded in the packet `first` and, without another one between them, up
/// to the packet `last`.
#[pyclass(frozen, generic, get_all, module = "wrpl")]
pub struct Span {
    pub value: Py<PyAny>,
    pub first: Packet,
    pub last: Packet,
}

impl Span {
    fn new<T: Value>(py: Python<'_>, span: &vs::Span<T>) -> PyResult<Self> {
        Ok(Self {
            value: T::object(span, py)?,
            first: span.first.into(),
            last: span.last.into(),
        })
    }

    fn found<T: Value>(
        py: Python<'_>,
        found: Result<&vs::Span<T>, vs::StateGap>,
    ) -> PyResult<Self> {
        Self::new(py, found.map_err(errors::unavailable)?)
    }
}

#[pymethods]
impl Span {
    /// Milliseconds from the last record of the value to a time. 0 from `first` to `last`, whose
    /// record then confirms the value, and also 0 before `first`, where it is no age. `None` if
    /// `last` has no clock.
    fn age_ms(&self, time_ms: &Bound<'_, PyAny>) -> PyResult<Option<u32>> {
        let time = time(time_ms)?;
        Ok(self.last.time_ms.map(|last| time.saturating_sub(last)))
    }

    /// A recorded `False` or 0 would be true, so the value has to be named.
    fn __bool__(&self) -> PyResult<bool> {
        Err(PyTypeError::new_err("a Span has no truth, use its value"))
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> PyResult<bool> {
        let Ok(other) = other.cast::<Self>() else {
            return Ok(false);
        };
        let (py, other) = (other.py(), other.get());
        Ok(self.first == other.first
            && self.last == other.last
            && self.value.bind(py).eq(other.value.bind(py))?)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["value", "first", "last"])
    }
}

/// A value of the library as `Span.value`.
trait Value: Sized {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>>;
}

impl Value for bool {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        span.value.into_py_any(py)
    }
}

impl Value for Option<i16> {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        span.value.into_py_any(py)
    }
}

record! {
    /// Remaining rounds and loading of one weapon.
    Load {
        /// With the loaded round. An absolute count, no sum of shots. `None` for a weapon
        /// without a limit. The capacity is not recorded.
        rounds: Option<u32>,
        /// The same by ammunition group, whose names are not recorded. Empty for an aircraft
        /// weapon without groups, and for all aircraft in client recordings, whose recorded
        /// groups are out of date and left out.
        by_group: Vec<Option<u32>>,
        /// `None` for aircraft, whose loading is not recorded.
        loading: Option<Loading>,
    }
}

impl Value for vs::Load {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let load = Load {
            rounds: span.value.rounds,
            by_group: span.value.by_set.to_vec(),
            loading: span.value.loading.map(Loading),
        };
        load.into_py_any(py)
    }
}

/// Loading of the weapon of a turret slot. The times are seconds of the mission, which agree
/// with the packet clock within about a millisecond.
#[pyclass(frozen, eq, module = "wrpl")]
#[derive(Clone, PartialEq)]
pub struct Loading(vs::Loading);

#[pymethods]
impl Loading {
    /// Place in `Load.by_group` that the next shot takes a round from.
    #[getter]
    fn loaded_group(&self) -> u8 {
        self.0.bullet_set
    }

    /// The place that is selected for loading next. Not checked against the list.
    #[getter]
    fn next_group(&self) -> u8 {
        self.0.next_bullet_set
    }

    /// When loading began, usually at the last shot. It moves on while loading is held up and
    /// can go back, so a change alone is no shot. `None` before the first shot.
    #[getter]
    fn start_seconds(&self) -> Option<f32> {
        self.0.start_seconds
    }

    /// When the weapon can fire again. `None` if no time is set, which does not say that the
    /// weapon is ready.
    #[getter]
    fn ready_seconds(&self) -> Option<f32> {
        self.0.ready_seconds
    }

    /// Seconds from a time in ms until `ready_seconds`, as far as known at the record. 0 once
    /// that has passed, which does not say that a round is left or that the weapon works.
    fn remaining_seconds(&self, time_ms: &Bound<'_, PyAny>) -> PyResult<Option<f32>> {
        Ok(self.0.remaining_seconds(time(time_ms)?))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        let fields = [
            "loaded_group",
            "next_group",
            "start_seconds",
            "ready_seconds",
        ];
        repr(slf, &fields)
    }
}

/// A remaining time that counts down with the packet clock. A countdown with another end is
/// another `Span`. By itself, it does not prove that something happened.
#[pyclass(frozen, eq, module = "wrpl")]
#[derive(Clone, PartialEq)]
pub struct Countdown(vs::Span<vs::Countdown>);

#[pymethods]
impl Countdown {
    /// Seconds left at `Span.first`. `None` if nothing is counted.
    #[getter]
    fn seconds(&self) -> Option<f32> {
        self.0.value.seconds
    }

    /// Seconds left at `Span.last`. A countdown can pause without a record, so only this tells
    /// how far it came.
    #[getter]
    fn last_seconds(&self) -> Option<f32> {
        self.0.value.last_seconds
    }

    /// Seconds left at a time in ms, if the countdown goes on. This is no record: whether it
    /// did is known up to `Span.last` only. Below 0, the end passed without a record.
    fn remaining_seconds(&self, time_ms: &Bound<'_, PyAny>) -> PyResult<Option<f32>> {
        Ok(self.0.remaining_seconds(time(time_ms)?))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["seconds", "last_seconds"])
    }
}

impl Value for vs::Countdown {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        Countdown(*span).into_py_any(py)
    }
}

record! {
    /// One position of a crew. Its role is not recorded. For ships it is a group.
    CrewMember {
        /// Number of the member in the position. `None` if it is vacant.
        occupant: Option<u8>,
        is_lost: bool,
        /// The recorded flag of this position in this crew layout. It is often out of date,
        /// because a change of it alone usually records no layout. The state is
        /// `VehicleHistory.regenerating`.
        regenerating_flag: bool,
        /// Seconds from `Span.first` until another member takes the position. `None` if none
        /// is on the way. 0 is also recorded without a countdown before it, and for positions
        /// that are not lost, so it does not say that somebody takes the position now.
        replacement_seconds: Option<f32>,
    }
}

impl From<&reflection::CrewMember> for CrewMember {
    fn from(member: &reflection::CrewMember) -> Self {
        Self {
            occupant: Some(member.occupant_slot).filter(|&slot| slot != u8::MAX),
            is_lost: member.incapacitated,
            regenerating_flag: member.regenerating(),
            replacement_seconds: member.replacement_seconds.filter(|&s| s >= 0.0),
        }
    }
}

record! {
    /// The crew of a ground vehicle or ship.
    Crew {
        /// Crew that is left. For ships more than the `members`.
        alive: u16,
        /// Seconds of the mission from which on the crew can be healed again. It is set when a
        /// part was healed. `None` if no time is set.
        healing_ready_seconds: Option<f32>,
        members: Vec<CrewMember>,
    }
}

impl Value for vs::Crew {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let crew = Crew {
            alive: span.value.alive,
            healing_ready_seconds: span.value.healing_ready_seconds,
            members: span.value.members.iter().map(Into::into).collect(),
        };
        crew.into_py_any(py)
    }
}

record! {
    /// A part that burns.
    BurningPart {
        /// Place in the damage model of the vehicle, without a name.
        part: i16,
        /// Place in the list of all parts of the game version.
        global_part: i16,
        /// Place in a table of the game.
        fire_params: i32,
    }
}

record! {
    /// The parts of a vehicle that burn. The cause is not recorded.
    Fire {
        /// Can still be true for some milliseconds after the last part went out.
        is_burning: bool,
        parts: Vec<BurningPart>,
    }
}

impl Value for vs::Fire {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let part = |part: &vs::BurningPart| BurningPart {
            part: part.part_id,
            global_part: part.global_part_id,
            fire_params: part.fire_params_id,
        };
        let fire = Fire {
            is_burning: span.value.is_burning,
            parts: span.value.parts.iter().map(part).collect(),
        };
        fire.into_py_any(py)
    }
}

record! {
    /// The extinguishers of a vehicle.
    Extinguisher {
        /// Extinguishers that a tank has left. Always 0 for ships, which put out fires without
        /// one.
        count: u32,
        /// Seconds from `Span.first` until extinguishing ends. `None` if none is under way.
        seconds: Option<f32>,
        /// Seconds from `Span.first` that the crew is busy. Tanks only, and mostly recorded
        /// only with the start, so `None` does not say that the crew is free.
        crew_busy_seconds: Option<f32>,
        /// Seconds of the mission from which on the next one can be used. `None` if no time is
        /// set.
        ready_seconds: Option<f32>,
    }
}

impl Value for vs::Extinguisher {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let extinguisher = Extinguisher {
            count: span.value.count,
            seconds: span.value.seconds,
            crew_busy_seconds: span.value.crew_busy_seconds,
            ready_seconds: span.value.ready_seconds,
        };
        extinguisher.into_py_any(py)
    }
}

record! {
    /// One place for rounds or boxes.
    StowagePlace {
        is_empty: bool,
        /// Rounds or boxes, as recorded. `None` for an empty place, and for one that holds as
        /// many as it can, which is a number that is not recorded.
        amount: Option<i32>,
        /// A recorded byte without a known meaning. `None` for an empty place.
        raw_kind: Option<u8>,
    }
}

impl From<&AmmoStowageSlot> for StowagePlace {
    fn from(place: &AmmoStowageSlot) -> Self {
        let (amount, raw_kind) = match *place {
            AmmoStowageSlot::Empty => (None, None),
            AmmoStowageSlot::NonEmpty { slot_byte, amount } => {
                let amount = match amount {
                    AmmoStowageAmount::AtCapacity => None,
                    AmmoStowageAmount::Explicit(amount) => Some(amount),
                };
                (amount, Some(slot_byte))
            }
        };
        Self {
            is_empty: *place == AmmoStowageSlot::Empty,
            amount,
            raw_kind,
        }
    }
}

record! {
    /// Rounds or boxes outside of the weapons. Which stowage a place belongs to, where it is and
    /// how much it holds is not recorded, and neither is which places are a ready rack.
    Stowage {
        /// Recorded timers in seconds from `Span.first`, below 0 if one is overdue. One seems to
        /// belong to a transfer between two places. `None` if the record has no time, which does
        /// not say that nothing is under way.
        timer_seconds: Vec<Option<f32>>,
        /// In the order of the vehicle, which has no known meaning.
        places: Vec<StowagePlace>,
    }
}

impl Value for vs::Stowage {
    fn object(span: &vs::Span<Self>, py: Python<'_>) -> PyResult<Py<PyAny>> {
        let stowage = Stowage {
            timer_seconds: span.value.timer_seconds.to_vec(),
            places: span.value.places.iter().map(Into::into).collect(),
        };
        stowage.into_py_any(py)
    }
}

record! {
    /// A part that was restored, by whatever cause.
    RestoredPart {
        /// Place in the damage model of the vehicle, without a name.
        part: i16,
        /// Place in the list of all parts of the game version.
        global_part: i16,
        /// Health that the part gets, 1 or more for all of it.
        target_relative_hp: f32,
    }
}

impl From<vs::RestoredPart> for RestoredPart {
    fn from(part: vs::RestoredPart) -> Self {
        Self {
            part: part.part_id,
            global_part: part.global_part_id,
            target_relative_hp: part.target_relative_hp,
        }
    }
}

/// The recorded states of one vehicle in a shared report.
#[derive(Clone)]
pub struct States {
    pub inner: Arc<Inner>,
    /// Place in `Inner::vehicle_states`.
    pub vehicle: usize,
}

impl States {
    fn get(&self) -> &vs::VehicleHistory {
        &self.inner.vehicle_states()[self.vehicle]
    }

    fn records(&self, list: StateList) -> Records {
        Records::new(&self.inner, List::States(self.vehicle, list))
    }
}

impl PartialEq for States {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner) && self.vehicle == other.vehicle
    }
}

impl Eq for States {}

impl Hash for States {
    fn hash<H: Hasher>(&self, state: &mut H) {
        std::ptr::from_ref(self.get()).hash(state);
    }
}

/// A list of the states of a vehicle, by places in the lists of the library.
pub enum StateList {
    Weapons,
    Loads(usize),
    Repair(Range<usize>),
    Repairs(Vec<RepairPlaces>),
    Restored(Range<usize>),
    Replenishments,
    Replenishment(usize),
    ReplenishmentEnds(usize, Vec<(usize, Option<vs::CountdownEnd>)>),
    Crew,
    Healing,
    HealingPart,
    Regenerating,
    Fire,
    Extinguisher(Range<usize>),
    Extinguishings(Vec<Range<usize>>),
    Stowage,
}

impl StateList {
    pub fn len(&self, v: &vs::VehicleHistory) -> usize {
        match self {
            Self::Weapons => v.weapons.len(),
            &Self::Loads(weapon) => v.weapons[weapon].loads.len(),
            Self::Repair(places) | Self::Restored(places) | Self::Extinguisher(places) => {
                places.len()
            }
            Self::Repairs(repairs) => repairs.len(),
            Self::Replenishments => v.replenishment.len(),
            &Self::Replenishment(group) => v.replenishment[group].countdown.len(),
            Self::ReplenishmentEnds(_, ends) => ends.len(),
            Self::Crew => v.crew.len(),
            Self::Healing => v.healing.len(),
            Self::HealingPart => v.healing_part.len(),
            Self::Regenerating => v.regenerating.len(),
            Self::Fire => v.fire.len(),
            Self::Extinguishings(uses) => uses.len(),
            Self::Stowage => v.stowage.len(),
        }
    }

    /// The caller has checked the index.
    pub fn item(&self, py: Python<'_>, states: States, i: usize) -> PyResult<Py<PyAny>> {
        let v = states.get();
        let span = match self {
            Self::Weapons => return WeaponHistory { states, weapon: i }.into_py_any(py),
            Self::Replenishments => return Replenishment { states, group: i }.into_py_any(py),
            Self::Repairs(repairs) => {
                let places = repairs[i].clone();
                return Repair { states, places }.into_py_any(py);
            }
            Self::Extinguishings(uses) => {
                let records = uses[i].clone();
                return Extinguishing { states, records }.into_py_any(py);
            }
            Self::Restored(places) => {
                let part = v.restored[places.start + i].map(RestoredPart::from);
                return Observation::new(py, part)?.into_py_any(py);
            }
            &Self::ReplenishmentEnds(group, ref ends) => {
                let (place, end) = ends[i];
                let span = Span::new(py, &v.replenishment[group].countdown[place])?;
                return (span, end.map(Name::name)).into_py_any(py);
            }
            &Self::Loads(weapon) => Span::new(py, &v.weapons[weapon].loads[i]),
            Self::Repair(places) => Span::new(py, &v.repair[places.start + i]),
            &Self::Replenishment(group) => Span::new(py, &v.replenishment[group].countdown[i]),
            Self::Crew => Span::new(py, &v.crew[i]),
            Self::Healing => Span::new(py, &v.healing[i]),
            Self::HealingPart => Span::new(py, &v.healing_part[i]),
            Self::Regenerating => Span::new(py, &v.regenerating[i]),
            Self::Fire => Span::new(py, &v.fire[i]),
            Self::Extinguisher(places) => Span::new(py, &v.extinguisher[places.start + i]),
            Self::Stowage => Span::new(py, &v.stowage[i]),
        };
        span?.into_py_any(py)
    }
}

/// The places of a part of a list that the library gave.
fn places<T>(list: &[T], part: &[T]) -> Range<usize> {
    // An empty one need not point into the list.
    if part.is_empty() {
        return 0..0;
    }
    let start = (part.as_ptr().addr() - list.as_ptr().addr()) / size_of::<T>();
    start..start + part.len()
}

/// Recorded rounds, loading, repairs, replenishment, crew, healing, fires, extinguishers and
/// stowages of one vehicle.
///
/// The lists are in packet order. The lookups give the latest record up to a moment, however old
/// it is, see `Span.age_ms`, and raise `UnavailableError` if it is not known. Neither the death
/// of the vehicle nor a respawn in the same entity ends a list or clears a value. Weapons are
/// recorded for all kinds of vehicles, everything else for ground vehicles and ships only.
#[pyclass(frozen, eq, hash, module = "wrpl")]
#[derive(PartialEq, Eq, Hash)]
pub struct VehicleHistory(pub States);

#[pymethods]
impl VehicleHistory {
    /// The vehicle. A later one with the same `entity` has a history of its own.
    #[getter]
    fn id(&self) -> VehicleId {
        self.0.get().episode.into()
    }

    /// The packet in which the vehicle left the recording. `None` if no removal was recorded,
    /// which does not say that it was there until the end, for example after a missing part.
    #[getter]
    fn removed(&self) -> Option<Packet> {
        self.0.get().removed.map(Into::into)
    }

    /// The packet at which a limit ended the histories of all vehicles.
    #[getter]
    fn ended(&self) -> Option<Packet> {
        let states = self.0.inner.report().vehicle_states.as_ref();
        states.and_then(|states| states.ended).map(Into::into)
    }

    /// Weapons with at least one record. In a client recording, those of ground vehicles and
    /// ships are only recorded for the recorder's vehicle.
    #[getter]
    fn weapons(&self) -> Records {
        self.0.records(StateList::Weapons)
    }

    /// The countdown of the repair in progress, see also `repairs`.
    #[getter]
    fn repair(&self) -> Records {
        let all = 0..self.0.get().repair.len();
        self.0.records(StateList::Repair(all))
    }

    /// Each repair from its first record to its end. This searches `repair`, so keep the
    /// sequence.
    #[getter]
    fn repairs(&self) -> Records {
        let v = self.0.get();
        let repairs = v.repairs().map(|repair| RepairPlaces {
            countdown: places(&v.repair, repair.countdown),
            restored: places(&v.restored, repair.restored),
        });
        self.0.records(StateList::Repairs(repairs.collect()))
    }

    /// Every part that was restored, by whatever cause.
    #[getter]
    fn restored(&self) -> Records {
        let all = 0..self.0.get().restored.len();
        self.0.records(StateList::Restored(all))
    }

    /// The countdowns until the next rounds, one for each group of weapons that has any.
    #[getter]
    fn replenishment(&self) -> Records {
        self.0.records(StateList::Replenishments)
    }

    #[getter]
    fn crew(&self) -> Records {
        self.0.records(StateList::Crew)
    }

    /// The countdown until a crew part is healed. It can also stop before.
    /// `Crew.healing_ready_seconds` shows that the part was healed.
    #[getter]
    fn healing(&self) -> Records {
        self.0.records(StateList::Healing)
    }

    /// The crew part that is healed, as `RestoredPart.global_part`, or `None` for a recorded "no
    /// part". A vehicle that is destroyed with a lost crew part names one too.
    #[getter]
    fn healing_part(&self) -> Records {
        self.0.records(StateList::HealingPart)
    }

    /// Whether the health of any crew part of a tank rises on its own, from records of its own.
    /// Not `CrewMember.regenerating_flag`, which is often out of date.
    #[getter]
    fn regenerating(&self) -> Records {
        self.0.records(StateList::Regenerating)
    }

    /// The burning parts. A fire can end by itself, so its end does not say that it was put out.
    #[getter]
    fn fire(&self) -> Records {
        self.0.records(StateList::Fire)
    }

    /// The extinguishers, see also `extinguishings`.
    #[getter]
    fn extinguisher(&self) -> Records {
        let all = 0..self.0.get().extinguisher.len();
        self.0.records(StateList::Extinguisher(all))
    }

    /// Each use of an extinguisher from its first record to its end. This searches
    /// `extinguisher`, so keep the sequence.
    #[getter]
    fn extinguishings(&self) -> Records {
        let v = self.0.get();
        let uses = v.extinguishings();
        let uses = uses.map(|used| places(&v.extinguisher, used.records));
        self.0.records(StateList::Extinguishings(uses.collect()))
    }

    #[getter]
    fn stowage(&self) -> Records {
        self.0.records(StateList::Stowage)
    }

    fn repair_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().repair_at(moment(when)?))
    }

    fn crew_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().crew_at(moment(when)?))
    }

    fn healing_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().healing_at(moment(when)?))
    }

    fn healing_part_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().healing_part_at(moment(when)?))
    }

    fn regenerating_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().regenerating_at(moment(when)?))
    }

    fn fire_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().fire_at(moment(when)?))
    }

    fn extinguisher_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().extinguisher_at(moment(when)?))
    }

    fn stowage_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        Span::found(py, self.0.get().stowage_at(moment(when)?))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["id", "removed"])
    }
}

/// The recorded loads of one weapon, which the recording does not name. Either `turret_slot` or
/// `weapon_position` tells which one it is.
#[pyclass(frozen, eq, hash, module = "wrpl")]
#[derive(PartialEq, Eq, Hash)]
pub struct WeaponHistory {
    states: States,
    weapon: usize,
}

impl WeaponHistory {
    fn get(&self) -> &vs::WeaponHistory {
        &self.states.get().weapons[self.weapon]
    }
}

#[pymethods]
impl WeaponHistory {
    /// Ground vehicles and ships: the weapon of a turret slot, as `Turret.slot`.
    #[getter]
    fn turret_slot(&self) -> Option<u8> {
        match self.get().weapon {
            vs::WeaponPlace::Turret(slot) => Some(slot.0),
            vs::WeaponPlace::List(_) => None,
        }
    }

    /// Aircraft: place in the vehicle's list of weapons.
    #[getter]
    fn weapon_position(&self) -> Option<u32> {
        match self.get().weapon {
            vs::WeaponPlace::Turret(_) => None,
            vs::WeaponPlace::List(position) => Some(position.0),
        }
    }

    #[getter]
    fn loads(&self) -> Records {
        self.states.records(StateList::Loads(self.weapon))
    }

    fn load_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        let load = self.states.get().load_at(self.get().weapon, moment(when)?);
        Span::found(py, load)
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["turret_slot", "weapon_position"])
    }
}

/// The countdown until a vehicle gets more rounds for one group of weapons. The slots of the
/// group are not recorded.
#[pyclass(frozen, eq, hash, module = "wrpl")]
#[derive(PartialEq, Eq, Hash)]
pub struct Replenishment {
    states: States,
    group: usize,
}

impl Replenishment {
    fn get(&self) -> &vs::Replenishment {
        &self.states.get().replenishment[self.group]
    }
}

#[pymethods]
impl Replenishment {
    /// The group, by the name of the recorded variable, for example `"bullet"` or `"rocket"`.
    #[getter]
    fn kind(&self) -> &'static str {
        self.get().kind.name()
    }

    #[getter]
    fn countdown(&self) -> Records {
        self.states.records(StateList::Replenishment(self.group))
    }

    /// Every running countdown with how it went on: `"ran_out"`, `"paused"`, `"stopped"` with
    /// time left, or `"changed"` to another time. `None` if the records end first or the clock
    /// does not tell. New rounds are only in `Load`. This searches `countdown`, so keep the
    /// sequence.
    #[getter]
    fn ends(&self) -> Records {
        let group = self.get();
        let place = |span| places(&group.countdown, std::slice::from_ref(span)).start;
        let ends = group.ends().map(|(span, end)| (place(span), end));
        let ends = StateList::ReplenishmentEnds(self.group, ends.collect());
        self.states.records(ends)
    }

    fn countdown_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Span> {
        let states = self.states.get();
        Span::found(py, states.replenishment_at(self.get().kind, moment(when)?))
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["kind"])
    }
}

/// The lists of a `vs::Repair` by their places.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct RepairPlaces {
    countdown: Range<usize>,
    restored: Range<usize>,
}

/// One repair: the time from which a countdown was recorded until none was. Neither who requested
/// it nor why it stopped is recorded.
#[pyclass(frozen, eq, hash, module = "wrpl")]
#[derive(PartialEq, Eq, Hash)]
pub struct Repair {
    states: States,
    places: RepairPlaces,
}

impl Repair {
    fn get(&self) -> vs::Repair<'_> {
        let v = self.states.get();
        vs::Repair {
            countdown: &v.repair[self.places.countdown.clone()],
            end: v.repair.get(self.places.countdown.end).map(|s| s.first),
            restored: &v.restored[self.places.restored.clone()],
        }
    }
}

#[pymethods]
impl Repair {
    /// There is another `Span` when its end changed.
    #[getter]
    fn countdown(&self) -> Records {
        let places = self.places.countdown.clone();
        self.states.records(StateList::Repair(places))
    }

    /// The first record without a countdown. `None` if the records end before it.
    #[getter]
    fn end(&self) -> Option<Packet> {
        self.get().end.map(Into::into)
    }

    /// The parts restored with the end. Those restored while the repair ran are only in
    /// `VehicleHistory.restored`.
    #[getter]
    fn restored(&self) -> Records {
        let places = self.places.restored.clone();
        self.states.records(StateList::Restored(places))
    }

    /// Seconds that were left at `end`, by the last record before it. `None` if the end was not
    /// recorded or if the clock went back.
    #[getter]
    fn seconds_left_at_end(&self) -> Option<f32> {
        self.get().seconds_left_at_end()
    }

    /// Whether the time ran out and parts were restored with it. `False` if the repair stopped
    /// before or restored nothing. `None` if that is not known, because the end was not
    /// recorded, or only late and without a part, or because the clock went back.
    #[getter]
    fn is_completed(&self) -> Option<bool> {
        self.get().is_completed()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["end", "is_completed"])
    }
}

/// One use of an extinguisher, from the first record with a time until it ends to the first
/// without. Whether the player or the game began it is not recorded.
#[pyclass(frozen, eq, hash, module = "wrpl")]
#[derive(PartialEq, Eq, Hash)]
pub struct Extinguishing {
    states: States,
    records: Range<usize>,
}

impl Extinguishing {
    fn get(&self) -> vs::Extinguishing<'_> {
        let all = &self.states.get().extinguisher;
        vs::Extinguishing {
            records: &all[self.records.clone()],
            end: all.get(self.records.end),
        }
    }
}

#[pymethods]
impl Extinguishing {
    #[getter]
    fn records(&self) -> Records {
        let places = self.records.clone();
        self.states.records(StateList::Extinguisher(places))
    }

    /// `None` if the records end before it, as they do for a destroyed vehicle.
    #[getter]
    fn end(&self, py: Python<'_>) -> PyResult<Option<Span>> {
        self.get().end.map(|end| Span::new(py, end)).transpose()
    }

    /// Whether it ended at its time. Other parts can still burn then. `False` if it stopped
    /// before. `None` if that is not known, because the end was not recorded, or only late, or
    /// because the clock went back.
    #[getter]
    fn is_completed(&self) -> Option<bool> {
        self.get().is_completed()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["end", "is_completed"])
    }
}
