//! Players, their statistics and histories.

use std::collections::BTreeMap;
use std::sync::Arc;

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use wr::players::{PlayerEntry, PlayerEvent as P};
use wr::stats::Stat;
use wrpl_reconstruct as wr;

use crate::errors;
use crate::events::Event;
use crate::names::{Name, OTHER};
use crate::records::{List, Records};
use crate::report::{Inner, ResultRow};
use crate::values::{Observation, Packet, PlayerId, VehicleId, moment, record, repr, text};
use crate::vehicles::observed_view;

fn statistic(value: &str) -> PyResult<Stat> {
    let found = Stat::ALL.iter().find(|stat| stat.name() == value);
    found.copied().ok_or_else(|| {
        // Collecting the names keeps LLVM 23 busy for minutes.
        let mut text = String::from("a statistic is one of");
        for (i, stat) in Stat::ALL.iter().enumerate() {
            text.push_str(if i == 0 { " " } else { ", " });
            text.push_str(stat.name());
        }
        PyValueError::new_err(text)
    })
}

record! {
    /// An interval in which a vehicle is established for a player. No spawn, and the
    /// vehicle need not be alive.
    PlayerVehicle {
        vehicle: VehicleId,
        start: Packet,
        /// The first packet after the interval. `None` if the vehicle was established to
        /// the last packet that is known.
        end: Option<Packet>,
    }
}

/// One account at one slot.
#[pyclass(frozen, module = "wrpl")]
pub struct Player {
    pub inner: Arc<Inner>,
    pub index: usize,
}

impl Player {
    fn get(&self) -> &wr::players::Player<'_> {
        &self.inner.players()[self.index]
    }
}

#[pymethods]
impl Player {
    #[getter]
    fn id(&self) -> PlayerId {
        self.get().id.into()
    }

    #[getter]
    fn slot(&self) -> u16 {
        self.get().id.slot.0
    }

    /// The latest recorded display name, no identity. `None` if none was recorded. Needs
    /// `reconstruct(names=True)`. Also `None` if `Report.truncated` has `"player_records"`.
    #[getter]
    fn name(&self) -> PyResult<Option<String>> {
        if !self.inner.names {
            return Err(errors::not_requested("names=True"));
        }
        let record = self.get().record;
        Ok(record.and_then(|record| record.name.as_deref()).map(text))
    }

    /// 1 or 2 for the teams of a match. `None` if it is not known.
    #[getter]
    fn team(&self) -> Option<u8> {
        self.get().record?.team
    }

    /// The latest value of each statistic that was recorded. `None` if the report has no
    /// record of the player. `kills` counts aircraft only, `ground_kills` and `naval_kills`
    /// the others. Counters can overlap, so a sum of them is no total.
    #[getter]
    fn statistics(&self) -> Option<BTreeMap<&'static str, i32>> {
        let stats = self.get().record?.stats.iter();
        Some(stats.map(|(stat, &value)| (stat.name(), value)).collect())
    }

    /// The first recorded value of a statistic and each changed one.
    fn statistic(&self, statistic: &str) -> PyResult<Records> {
        let stat = self::statistic(statistic)?;
        Ok(Records::new(&self.inner, List::Statistic(self.index, stat)))
    }

    /// The latest value of a statistic up to a moment.
    fn statistic_at(
        &self,
        py: Python<'_>,
        statistic: &str,
        when: &Bound<'_, PyAny>,
    ) -> PyResult<Observation> {
        let stat = self::statistic(statistic)?;
        let value = self.get().statistic_at(stat, moment(when)?);
        Observation::new(py, value.map_err(errors::unavailable)?)
    }

    /// The first recorded bot flag of the account and each changed one.
    #[getter]
    fn bot_flags(&self) -> Records {
        Records::new(&self.inner, List::BotFlags(self.index))
    }

    /// Whether the game marked the player as a bot at a moment. A person's account can
    /// have the flag at first, so ask for the time of interest.
    fn bot_flag_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        let flag = self.get().bot_flag_at(moment(when)?);
        Observation::new(py, flag.map_err(errors::unavailable)?)
    }

    /// The vehicles of the player in packet order. One can appear again. Some are missing
    /// if `Report.truncated` has `"timeline"`.
    #[getter]
    fn vehicles(&self) -> Vec<PlayerVehicle> {
        let vehicle = |own: &wr::players::PlayerVehicle| PlayerVehicle {
            vehicle: own.episode.into(),
            start: own.from.into(),
            end: own.until.map(Into::into),
        };
        self.get().vehicles.iter().map(vehicle).collect()
    }

    /// The vehicle that is established for the player at a moment. `None` if none is.
    /// After a missing part or a seek entry, that does not mean that the player has none.
    fn vehicle_at(&self, when: &Bound<'_, PyAny>) -> PyResult<Option<VehicleId>> {
        let vehicle = self.get().vehicle_at(moment(when)?);
        let vehicle = vehicle.map_err(errors::unavailable)?;
        Ok(vehicle.map(|own| own.episode.into()))
    }

    /// The latest camera and aim of the player's vehicle up to a moment, since it is the
    /// player's. Needs `reconstruct(views=True)`.
    fn view_at(&self, py: Python<'_>, when: &Bound<'_, PyAny>) -> PyResult<Observation> {
        self.inner.need_views()?;
        observed_view(py, self.get().view_at(moment(when)?))
    }

    /// Every event that concerns the player, in packet order.
    #[getter]
    fn history(&self) -> Records {
        Records::new(&self.inner, List::History(self.index))
    }

    /// The player's row of the final results. `None` if there is not exactly one, or if
    /// `Report.truncated` has `"player_records"`. Raises as `Report.results`.
    #[getter]
    fn result(&self) -> PyResult<Option<ResultRow>> {
        self.inner.result_of(self.get().id)
    }

    /// The packet in which the account replaced another one at the slot.
    #[getter]
    fn since(&self) -> Option<Packet> {
        self.get().since.map(Into::into)
    }

    /// The packet in which another account took the slot.
    #[getter]
    fn replaced_at(&self) -> Option<Packet> {
        self.get().replaced.map(Into::into)
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        let other = other.cast::<Self>().map(Bound::get);
        other.is_ok_and(|o| Arc::ptr_eq(&self.inner, &o.inner) && self.index == o.index)
    }

    fn __hash__(&self) -> usize {
        std::ptr::from_ref(self.get()).addr()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["id", "team"])
    }
}

/// The names of `role` in `wrpl-export`.
fn kind_name(event: &P<'_>) -> &'static str {
    match event {
        P::Identified { .. } => "identified",
        P::BotFlag { .. } => "bot_flag",
        P::VehicleEstablished { .. } => "vehicle_established",
        P::VehicleCleared => "vehicle_cleared",
        P::VehicleUnresolved { .. } => "vehicle_unresolved",
        P::ReferenceBound { .. } => "reference_bound",
        P::Respawned(_) => "respawned",
        P::VehicleCreated => "vehicle_created",
        P::VehicleState(_) => "vehicle_state",
        P::VehicleDied(_) => "vehicle_died",
        P::VehicleRevived(_) => "vehicle_revived",
        P::VehicleRemoved(_) => "vehicle_removed",
        P::OwnerGained => "owner_gained",
        P::OwnerLost => "owner_lost",
        P::DeathNotice => "death_notice",
        P::HitDealt(..) => "hit_dealt",
        P::HitReceived(_) => "hit_received",
        P::HitCopyReceived(_) => "hit_copy_received",
        P::DamageCredited(_) => "damage_credited",
        P::DamageNoticed(_) => "damage_noticed",
        P::HealthChanged(_) => "health_changed",
        P::PartKilled { .. } => "part_killed",
        P::PartRestored { .. } => "part_restored",
        P::KillCredited(_) => "kill_credited",
        P::KillWithoutCredit(_) => "kill_without_credit",
        P::VehicleKilled(_) => "vehicle_killed",
        P::Awarded(_) => "awarded",
        P::Statistic { .. } => "statistic",
        _ => OTHER,
    }
}

/// What one event says about a player. An event that concerns the player twice, such as a
/// hit on an own vehicle, gives two.
#[pyclass(frozen, module = "wrpl")]
pub struct PlayerEvent {
    pub inner: Arc<Inner>,
    pub player: usize,
    pub entry: usize,
}

impl PlayerEvent {
    fn get(&self) -> &PlayerEntry<'_> {
        &self.inner.players()[self.player].history[self.entry]
    }
}

#[pymethods]
impl PlayerEvent {
    /// The part of the player in it, for example `"kill_credited"` or `"hit_received"`.
    #[getter]
    fn kind(&self) -> &'static str {
        kind_name(&self.get().event)
    }

    /// The event itself.
    #[getter]
    fn event(&self) -> Event {
        Event::in_history(self.inner.clone(), self.player, self.entry)
    }

    /// The kind of evidence: `"action"`, `"report"`, `"state"`, `"transition"` or
    /// `"statistic"`. An action of the vehicle does not prove an input of the player.
    #[getter]
    fn basis(&self) -> &'static str {
        self.get().event.basis().name()
    }

    #[getter]
    fn at(&self) -> Packet {
        self.get().source.at.into()
    }

    /// The packet clock of `at`.
    #[getter]
    fn time_ms(&self) -> Option<u32> {
        self.get().time_ms()
    }

    /// The player's vehicle in the event. `None` if it names only the slot.
    #[getter]
    fn vehicle(&self) -> Option<VehicleId> {
        self.get().vehicle.map(Into::into)
    }

    /// The vehicle that is established for the player after the event.
    #[getter]
    fn current_vehicle(&self) -> Option<VehicleId> {
        self.get().current.ok().map(Into::into)
    }

    /// Why there is no `current_vehicle`.
    #[getter]
    fn current_gap(&self) -> Option<&'static str> {
        self.get().current.err().map(Name::name)
    }

    /// Another account can have taken the slot since a missing part.
    #[getter]
    fn is_unconfirmed(&self) -> bool {
        self.get().unconfirmed
    }

    /// As `Event.repeat_of`.
    #[getter]
    fn repeat_of(&self) -> Option<u64> {
        self.get().repeat_of()
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        let other = other.cast::<Self>();
        other.is_ok_and(|other| std::ptr::eq(self.get(), other.get().get()))
    }

    fn __hash__(&self) -> usize {
        std::ptr::from_ref(self.get()).addr()
    }

    fn __repr__(slf: &Bound<'_, Self>) -> PyResult<String> {
        repr(slf, &["kind", "time_ms", "vehicle"])
    }
}
