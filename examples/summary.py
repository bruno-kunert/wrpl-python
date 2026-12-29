"""A match summary: python examples/summary.py PART..."""

import sys

import wrpl

recording = wrpl.open(sys.argv[1:])
report = recording.reconstruct(names=True)

side = "server" if recording.is_server else "client"
print(f"{recording.mission} on {recording.level}, {side} recording of {recording.game_version}")
if not report.reached_end:
    print(f"incomplete: {report.stop_reason}, {len(report.part_gaps)} gaps between parts")
if report.truncated:
    print("cut by a limit:", ", ".join(report.truncated))

outcome = report.outcome
print("winner:", f"team {outcome.winner}" if outcome.winner else f"not known, {outcome.winner_gap}")

for player in report.players:
    statistics = player.statistics
    if statistics is None:
        continue
    # A statistic that was not recorded is absent, not 0.
    # `kills` counts aircraft only.
    columns = {
        "score": "score",
        "air": "kills",
        "ground": "ground_kills",
        "naval": "naval_kills",
        "deaths": "deaths",
    }
    values = [f"{title} {statistics.get(name, '?'):>5}" for title, name in columns.items()]
    print(f"team {player.team or '?'}  {player.name or '?':20}", *values)
