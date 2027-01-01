# Names

Gaps, states and kinds are strings. Each is mapped by hand to a variant of the Rust library in `src/names.rs`, `src/events.rs`, `src/players.rs` or `src/mission.rs`. A release that renames one says so. New ones can be added, so do not treat a list as complete. A variant that this version of the package does not know is `other`, among the issues also `timeline_other`, `views_other` and `vehicle_states_other`.

## Why a value is not known

`UnavailableError.reason`:

| Reason | Meaning | Raised by |
|---|---|---|
| `not_observed` | Nothing was recorded up to the moment | Players, views, turrets, states, client camera, telemetry, mission |
| `missing_part` | The moment is in a missing part, or nothing was recorded since a missing part or a seek entry. For players, views, turrets, client camera, telemetry and the mission also a time before the seek entry. For states only a missing part | All |
| `untimed` | The packet clock does not tell, because it [goes back over the time](design.md#lookups-by-time) or a packet has none. A lookup by packet has no such gap | Players, views, turrets, states, client camera, telemetry, mission |
| `replaced` | Another account took the slot, or another definition the index of the objective | `bot_flag_at`, `Objective.state_at` |
| `timeline_ended` | A limit ended the timeline before the moment, or left out the record of the player | Players |
| `no_vehicle` | The player has no established vehicle | `Player.view_at` |
| `removed` | The vehicle was removed | Views, turrets, states |
| `ended` | A limit ended the list, or for `Player.view_at` the timeline, before the moment | Views, turrets, states, client camera, telemetry, mission |
| `after_end` | The time is after `Report.highest_ms` (or no packet has a clock) | States, client camera, telemetry |
| `beyond_observed_time` | The recording never reached the time. States, client camera and telemetry have `after_end` for it. The others do not check this and give the last value, so compare with `Report.highest_ms` | World |
| `no_replay_time` | No packet has a clock. From `resolve` also a time before the first packet, where `world_at` gives an empty world and `Vehicle.state_at` gives `None` | World |
| `incomplete_tail` | The recording ended early, and the time is its highest clock | World |
| `clock_regression` | The time is in one of `Report.regressed_times`. Use a packet | World |
| `before_entry` | The time is before the seek entry | World |
| `not_retained` | A limit ended the history of the world before | World |

- Players: `Report.player_at`, `Player.statistic_at`, `Player.bot_flag_at` and `Player.vehicle_at`, which gives `None` instead of `not_observed`.
- Views: `Player.view_at` and `Vehicle.view_at`.
- Turrets: `Vehicle.turrets_at`.
- States: `WeaponHistory.load_at`, `Replenishment.countdown_at` and the lookups of `VehicleHistory`.
- Client camera: `Report.client_camera_at`, `ClientCamera.at` and `ClientCamera.mode_at`.
- Telemetry: `Report.telemetry_at` and `AircraftTelemetry.at`.
- Mission: `Mission.match_at`, `Mission.team_at` and `Objective.state_at`.
- World: `Report.world_at`, `Report.resolve` and `Vehicle.state_at`.

The library's other names `observed_prefix`, `includes_untimed_packets` and `not_requested` are no reasons: `Moment.is_exact` and `NotRequestedError` say the same.

`PlayerEvent.current_gap`, why no vehicle is established for the player: `no_reference` (none was recorded), `cleared` (the latest reference names none), `not_live`, `owner_not_confirmed`, `removed`, `replaced` (another account took the slot) and `missing_part`.

`Target.gap`:

- For a unit reference `no_unit`, `alternate_table` (a table whose units are not decoded), `unsupported` (a reference without a known meaning), `unbound` (no live vehicle has the index), `ambiguous` (several have it) and `before_entry` (it can be from before a seek entry or missing part).
- For an entity `not_observed`, `removed`, `different_generation` (its number is used by another one) and `before_entry`.

`Projectile.launcher.gap` has the names for an entity.

`PlayerState.gap`: `episode_ended`, `missing_unit_storage` (the entity is not known to be a vehicle), `missing_owner`, `different_owner`, `current_not_confirmed`, or `entity_at_observation_` with one of the four names for an entity.

`Outcome.winner_gap`: `not_recorded`, `conflict`, `results_unreadable`. `ResultRow.player_gap`: `no_single_player`, `not_requested`, `player_records_truncated`.

## States

| Attribute | Names |
|---|---|
| `VehicleState.state`, `VehicleStatus.state` | `alive`, `ready_to_die`, `dead`, `destroyed`, `exploded`, `unknown_N` for another recorded value N |
| `VehicleStatus.state` of `vehicle_removed` | `alive`, `dead`, `no_state` |
| `World.scope` | `from_start`, `since_missing_part`, `since_seek_entry` |
| `Report.stop_reason` | `completed`, `missing_continuation`, `missing_start_part`, `seek_snapshot_continuation`, `unexpected_part_eof`, `continuation_cycle` |
| `Part.role` | `initial`, `ordinary_continuation`, `seek_snapshot`, `client_or_unclassified` |
| `Results.status`, `Outcome.recorder_status` | `success`, `fail`, `other` for another recorded text |
| `HitDetail.role` | `offender`, `victim`, `unset_N` for another recorded value N |
| `provenance` | `observed`, `reconstructed` |
| `PlayerEvent.basis` | `action`, `report`, `state`, `transition`, `statistic` |
| `MotionSample.carrier` | `aircraft`, `f074`, `f073` |
| `TurretState.carrier` | `f074`, `f073` |
| `MotionSample.frame` | `absolute`, `datum_relative_height` |
| `Replenishment.kind` | `bullet`, `secondary_bullet`, `rocket`, `smoke_grenade`, `torpedo`, `bomb`, `machine_gun`, `coaxial_gun`, `mortar`, by the name of the recorded variable |
| `Replenishment.ends` | `ran_out`, `paused` (it went on with about the same time), `stopped` (it ended with time left), `changed` (it went on with another time) |
| `CameraReference.kind` | `hero`, `hero_non_alive`, `attached`, `attached_unresolved`, `unavailable`, `other` |

## Client cockpit telemetry channels

`TelemetryChannel.kind`: `indicated_airspeed`, `rudder_pedal`, `elevator_stick`, `aileron_stick`, `vertical_speed`, `altimeter_mod_10k`, `altimeter_mod_1k`, `altimeter`, `radio_altimeter`, `horizon_roll`, `horizon_pitch`, `slip_indicator`, `turn_rate`, `compass_heading`, `host_clock_hour`, `host_clock_minute`, `host_clock_second`, `engine_rpm`, `engine_oil_temperature_c`, `engine_coolant_or_exhaust_temperature_c`, `fuel_mass_kg`, `engine_fuel_flow_kg_per_min`, `airbrake`, `landing_gear`, `flaps`, `wing_sweep`, `elevator_trim`, `engine_throttle`, `weapon_ammo_counter`, `mach`, `normal_load_factor_g`, `normal_load_factor_min_g`, `normal_load_factor_max_g`, `angle_of_attack_deg`, `canopy`, `other`.

## Mission

| Attribute | Names |
|---|---|
| `ObjectiveId.category` | `zone`, `airfield`, `task` |
| `Objective.kind` | `capture_zone`, `bombing_zone`, `exit_zone`, `rearm_zone`, `pickup_zone`, `airfield`, `task`, `other` for another class of zone |
| `Area.shape` | `sphere`, `box`, `cylinder`, `point`, `polygon`, `unknown_N` for another recorded value N |
| `MatchState.phase` | `ready_to_start`, `in_respawn`, `in_flight`, `has_left`, `other_N` for another recorded value N |
| `ObjectiveState.status` | `reset`, `active`, `completed`, `failed`, `unknown_N` for another recorded value N |

`MissionEvent.kind` says what `before` and `after` are:

| Kind | Values |
|---|---|
| `phase`, `time_left` | As in `MatchState` |
| `tickets`, `zone_score`, `team_score` | As in `TeamState`, of `team` |
| `owner`, `progress`, `capturing`, `integrity`, `flags`, `active`, `status` | As in `ObjectiveState`, of `objective` |
| `defined`, `area_changed`, `zone_reset`, `debriefing` | None. `debriefing` is a client that is sent to its results |

## Projectiles

| Attribute | Names |
|---|---|
| `Projectile.kind` | `rocket`, `bomb`, `torpedo`, `payload`, `jettisoned` |
| `Projectile.guidance` | `optical`, `optical_flow`, `laser`, `radar`, `sonar`, `sns` (satellite navigation), `saclos`, `mclos` |
| `Projectile.end` | `explosion`, `removal`, `open` |

`Weapon.trigger_name` is the game's name of a weapon class, as the parser gives it: `machine gun`, `cannon`, `additional gun`, `rockets`, `bombs`, `mines`, `torpedoes`, `atgm`, `aam`, `guided bombs`, `fuel tanks`, `boosters`, `undercarriage`, `airdrops`, `countermeasures`, `towed decoys`, `special gun`, `smoke`, `targetingPod`, and `gunnerN` from 19 on.

## Statistics

`score`, `kills`, `team_kills`, `deaths`, `ground_kills`, `human_kills`, `naval_kills`, `ai_kills`, `ai_ground_kills`, `ai_naval_kills`, `assists`, `capture_zone`, `damage_zone`, `destroy_zone`, `spawn_score`, `scout_kills`, `award_damage`, `air_severe_damage`, `ship_severe_damage`, `missile_evades`, `shell_interceptions`.

## Issues

`Report.issues` counts what did not decode or resolve. It is for diagnosis.

- Traversal: `after_part_boundary`, `clock_regression`, `untimed_state_packet`.
- Decoding: `ecs_decode`, `ecs_construction`, `ecs_component`, `missing_message_classes`, `mpi_envelope`, `mpi_decode`, `reflection_decode`, `reflection_reference`, `aircraft_decode`, `ground_decode`, `missing_ground_base`, `missing_ground_height_datum`.
- Entities: `duplicate_entity_creation`, `concurrent_entity_generations`, `unobserved_removal`, `entity_not_observed`, `entity_removed`, `entity_generation_mismatch`.
- Vehicles and owners: `missing_unit_index`, `invalid_unit_index`, `malformed_unit_index`, `malformed_unit_type`, `malformed_owner_slot`, `malformed_owner_current`, `malformed_unit_version`, `model_too_long`, `unit_index_unbound`, `unit_index_ambiguous`, `missing_unit_storage`, `unknown_owner_slot`, `missing_owner`, `player_owner_disagrees`, `player_current_not_confirmed`.
- After a seek entry or a missing part: `entity_before_entry`, `ecs_registry_before_entry`, `unit_index_before_entry`, `ground_base_before_entry`, `reference_identity_before_entry`.
- Timeline: `timeline_message_decode`, `timeline_hit_context_detail`, `timeline_ecs_message_decode`, `timeline_damage_baseline_reset`, `timeline_account_changed`, `timeline_damage_without_episode`, `timeline_player_record_omitted`, `timeline_message_limit`, `timeline_repeat_window_full`, `timeline_damage_baseline_budget`, `timeline_part_changes_omitted`, `timeline_chat_decode`, `timeline_text_budget`.
- Others: `views_decode`, `views_` with a name from above, `projectiles_decode`, `projectiles_unattached` (samples and explosions of no known projectile), `mission_decode`, `mission_undefined_objective`, `client_camera_decode`, `telemetry_decode`. With `turrets=True`, `views_` also counts turret records. With `vehicle_states=True` also `vehicle_states_decode`, and `vehicle_states_` with a name from above for records that name no live vehicle.

The kinds of events are `Literal` types in the [stub](../python/wrpl/_wrpl.pyi), and [`Report.truncated`](../src/report.rs) describes its names in its docstring.
