#!/usr/bin/env python3
"""Transfer existing exact native fingerprints/results, never recompute physics."""
from pathlib import Path
import gzip,json,math
ROOT=Path(__file__).resolve().parents[1]

def main():
    fixtures={f['id']:f for f in json.loads((ROOT/'experiments/opponent_physics_v2/results/career-fixtures-v1.json').read_text())['fixtures']}
    vectors=[]
    for era in [1,2]:
        rows=json.loads(gzip.decompress((ROOT/f'experiments/early_budget_envelope_v1/results/era{era}-v1.json.gz').read_bytes()))['rows']
        for circuit,budget in sorted({(x['case']['circuit'],x['case']['effective_budget']) for x in rows if x['case']['kind']=='field_envelope_v1'}):
            group=[x for x in rows if x['case']['circuit']==circuit and x['case']['effective_budget']==budget and x['case']['kind']=='field_envelope_v1']
            player=next(x for x in group if x['case']['id'].endswith('/player/franz_preparation'))
            c=player['case'];wire=json.loads(json.dumps(fixtures[c['fixture_id']]['preparedRequests'][0]['request']))
            inp=wire['input'];wire['seed']=c['seed'];inp.update(seed=c['seed'],track_id=circuit,laps=sum(s['laps'] for s in c['strategy']['stints']))
            inp['pit_strategy']={'player_pit_laps':c['strategy']['pit_laps']}
            tuning=dict(zip(['aero_points','chassis_points','engine_points','cooling_points'],c['effective_allocation']))
            tuning.update(gear_ratio_slider=c['gear'],downforce_slider=c['downforce']);inp['player_tuning']=tuning
            car=next(x for x in inp['competitors'] if x['is_player']);car.update(budget_cap=budget,tuning=tuning,stint_strategy=c['strategy']);car.pop('points',None)
            inp['competitor_vehicle_components']=({'player':{'schema_version':'pitgun.racing-vehicle-components/v1','engine_id':'v8_1970','aero_id':'basic'}} if era==2 else {})
            selected={x['case']['actor']:x for x in group if x['case']['actor']!='balanced_reference'};selected['player']=player
            assert len(selected)==10
            expected={actor:{'physical_input_digest':x['data']['receipt']['physical_input_digest'],
                'lap_times_ms':[math.floor(l['time_s']*1000+.5)+(round(x['data']['receipt']['pit_loss_s']*1000) if l['lap'] in x['case']['strategy']['pit_laps'] else 0) for l in x['data']['laps']]} for actor,x in selected.items()}
            vectors.append({'id':f'{era}/{circuit}/{budget}','request':wire,'expected':expected,'full_race_qa':(era,circuit,budget) in [(1,'MONZA',8),(2,'MONTREAL',24)]})
    assert len(vectors)==40
    import sys
    Path(sys.argv[1]).write_text(json.dumps({'schema':'pitgun.early-energy-retained-inputs/v1','vectors':vectors},indent=2)+'\n')
    print('Prepared40 retained fields /400 fingerprints, zero new simulation')

if __name__=='__main__':main()
