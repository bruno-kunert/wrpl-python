"""What happened to one player: python examples/timeline.py SLOT PART..."""

import sys

import wrpl

slot = int(sys.argv[1])
report = wrpl.open(sys.argv[2:]).reconstruct()

for player in report.players:
    if player.slot != slot:
        continue
    print(f"player {player.id}, team {player.team or '?'}")
    for entry in player.history:
        # The recording has some messages twice.
        if entry.repeat_of is not None:
            continue
        match entry.event.detail:
            case wrpl.Kill(victim=victim):
                text = f"victim {victim.vehicle if victim else None}"
            case wrpl.Hit(detail=wrpl.HitDetail(flight=flight)):
                how = "explosion" if flight.is_explosion else "direct"
                far = flight.distance_from_launch
                text = f"{how}, {'?' if far is None else round(far)} m from the launch"
            case wrpl.StatisticChange(statistic=name, before=before, after=after):
                text = f"{name} {before} to {after}"
            case wrpl.VehicleStatus(state=state):
                text = state
            case _:
                text = ""
        print(f"{entry.time_ms} ms  {entry.kind:20} {text}")
