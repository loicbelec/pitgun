"""Generate paired offline inputs. No change to the calibrated nine-car field."""
import copy
import json
from pathlib import Path

HERE = Path(__file__).resolve().parent


def build():
    matrix = json.loads((HERE.parent / 'five_era_release_v1/portable-matrix-v1.json').read_text())
    sources = [matrix[i]['request'] for i in (0, 1, 2, 3, 13)]
    sources.append(json.loads((HERE / 'barcelona.json').read_text()))
    for source in sources:
        for variant, delay in [('reference', 0), ('power', 0), ('later4', 4), ('later6', 6)]:
            request = copy.deepcopy(source)
            data = request['input']
            player = next(c for c in data['competitors'] if c['is_player'])
            tune = player['tuning']
            if variant == 'power':
                tune['engine_points'] += tune['cooling_points']
                tune['cooling_points'] = 0
            data['player_tuning'] = tune
            if delay:
                plan = player['stint_strategy']
                plan['stints'][0]['laps'] += delay
                plan['stints'][-1]['laps'] -= delay
                plan['pit_laps'] = [n + delay for n in plan['pit_laps']]
                data['pit_strategy']['player_pit_laps'] = plan['pit_laps']
            name = f"{data['track_id']}-{data['era']}-{variant}"
            yield dict(name=name, request=request)


if __name__ == '__main__':
    print(json.dumps(list(build())))
