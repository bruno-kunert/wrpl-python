# Names

Gaps, states and kinds are strings. Each is mapped by hand to a variant of the Rust library in `src/names.rs`, `src/events.rs` or `src/players.rs`. A release that renames one says so. New ones can be added, so do not treat a list as complete. A variant that this version of the package does not know is `other`, among the issues also `timeline_other` and `views_other`.

## Why a value is not known

`UnavailableError.reason`:

| Reason | Meaning | Raised by |
|---|---|---|
| `not_observed` | Nothing was recorded up to the moment | Players, views |
| `missing_part` | The moment is in a missing part, or nothing was recorded since a missing part or a seek entry. For players and views also a time before the seek entry | All |
| `untimed` | The packet clock does not tell, because it goes back or a packet has none. A lookup by packet has no such gap | Players, views |
| `replaced` | Another account took the slot before | `bot_flag_at` |
| `timeline_ended` | A limit ended the timeline before the moment, or left out the record of the player | Players |
| `no_vehicle` | The player has no established vehicle | `Player.view_at` |
| `removed` | The vehicle was removed | Views |
| `ended` | A limit ended the views, or the timeline for a player, before the moment | Views |
| `beyond_observed_time` | The recording never reached the time. Players and views do not check this and give the last value, so compare with `Report.end_ms` | World |
| `no_replay_time` | No packet has a clock. From `resolve` also a time before the first packet, where `world_at` gives an empty world and `Vehicle.state_at` gives `None` | World |
| `incomplete_tail` | The recording ended early, and the time is not before its end | World |
| `clock_regression` | The clock goes back somewhere in the recording, so no time is accepted. Use a packet | World |
| `before_entry` | The time is before the seek entry | World |
| `not_retained` | A limit ended the history of the world before | World |

- Players: `Report.player_at`, `Player.statistic_at`, `Player.bot_flag_at` and `Player.vehicle_at`, which gives `None` instead of `not_observed`.
- Views: `Player.view_at` and `Vehicle.view_at`.
- World: `Report.world_at`, `Report.resolve` and `Vehicle.state_at`.

The library's other names `observed_prefix`, `includes_untimed_packets` and `not_requested` are no reasons: `Moment.is_exact` and `NotRequestedError` say the same.

`PlayerEvent.current_gap`, why no vehicle is established for the player: `no_reference` (none was recorded), `cleared` (the latest reference names none), `not_live`, `owner_not_confirmed`, `removed`, `replaced` (another account took the slot) and `missing_part`.

`Target.gap`:

- For a unit reference `no_unit`, `alternate_table` (a table whose units are not decoded), `unsupported` (a reference without a known meaning), `unbound` (no live vehicle has the index), `ambiguous` (several have it) and `before_entry` (it can be from before a seek entry or missing part).
- For an entity `not_observed`, `removed`, `different_generation` (its number is used by another one) and `before_entry`.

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
| `MotionSample.frame` | `absolute`, `datum_relative_height` |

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
- Others: `views_decode`, `views_` with a name from above, `projectiles_decode`, `mission_decode`, `mission_undefined_objective`.

The kinds of events are `Literal` types in the [stub](../python/wrpl/_wrpl.pyi), and [`Report.truncated`](../src/report.rs) describes its names in its docstring.
