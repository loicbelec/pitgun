#!/usr/bin/env python3
"""Offline reference/provenance checks and human-readable blueprint index."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT/'docs/physics/REFERENCE_REGISTRY.json'
INDEX = ROOT/'docs/physics/REFERENCE_REGISTRY.md'
STATUS = {
    'historical_identification_pending':'Identification historique à compléter',
    'order_of_magnitude_supported':'Ordre de grandeur étayé',
    'native_qualified_history_pending':'Qualification native, histoire à compléter',
    'bounded_candidate':'Candidat à couverture limitée',
    'owner_target':'Objectif de conception',
    'attribution_gap':'Attribution / génération à clarifier',
}


def local(path):
    result = (ROOT/path).resolve()
    result.relative_to(ROOT)
    if not result.is_file():
        raise ValueError('Missing local evidence: '+path)
    return result


def read(path):
    return json.loads(path.read_text())


def pointer(value, text):
    for part in text.split('/')[1:]:
        key = part.replace('~1','/').replace('~0','~')
        value = value[int(key)] if isinstance(value,list) else value[key]
    return value


def validate(data):
    if data['schema']!='pitgun.physics-reference-registry/v1':
        raise ValueError('Unexpected registry schema')
    sources = data['sources']
    ids = [s['id'] for s in sources]
    if len(set(ids))!=len(ids):
        raise ValueError('Duplicate source ID')
    known = set(ids)
    dois = [s['doi'].lower() for s in sources if s['doi']]
    if len(set(dois))!=len(dois):
        raise ValueError('Duplicate DOI: consolidate review records and aliases')
    for alias,target in data['aliases'].items():
        if alias in known or target not in known:
            raise ValueError('Invalid canonical alias: '+alias)
    for previous in data['legacy_registers']:
        if hashlib.sha256(local(previous['path']).read_bytes()).hexdigest()!=previous['sha256']:
            raise ValueError('Historical reference register changed: '+previous['path'])
    for s in sources:
        if not re.fullmatch('[a-z0-9-]+',s['id']) or not s['url'].startswith('https://'):
            raise ValueError('Invalid source identity/URL: '+s['id'])
        for key in ['title','organization','topics','role','pitgun_use','limitations','review','origin']:
            if not s.get(key):
                raise ValueError('Missing source field '+s['id']+':'+key)
        for path in s['used_in']:
            local(path)
        for old in s['legacy_records']:
            current = read(local(old['path']))['references'][old['record_index']]
            if current!=old['record']:
                raise ValueError('Inherited review record changed: '+s['id'])
        claim_ids = [c['id'] for c in s['claims']]
        if len(set(claim_ids))!=len(claim_ids):
            raise ValueError('Duplicate source claim: '+s['id'])
        for claim in s['claims']:
            if not claim['unit'] or not claim['conditions']:
                raise ValueError('Claim needs units and conditions: '+claim['id'])
    parameters = data['parameter_evidence']
    if len({t['id'] for t in parameters})!=len(parameters):
        raise ValueError('Duplicate parameter ID')
    binding_count = 0
    for item in parameters+data['open_gaps']:
        if not set(item['source_ids'])<=known:
            raise ValueError('Unknown source ID in '+item['id'])
    for target in parameters:
        if target['evidence_status'] not in STATUS:
            raise ValueError('Unknown evidence status: '+target['id'])
        for path in target['local_paths']:
            local(path)
        for binding in target['bindings']:
            actual = pointer(read(local(binding['path'])),binding['pointer'])
            expected = target['model_value']
            if 'value_key' in binding:
                expected = expected[binding['value_key']]
            if isinstance(actual,(int,float)) and not isinstance(actual,bool):
                equal = math.isclose(actual*binding['scale'],expected,rel_tol=1e-12,abs_tol=1e-12)
            else:
                equal = binding['scale']==1 and actual==expected
            if not equal:
                raise ValueError('Registry/model binding drift: '+target['id']+' '+binding['pointer'])
            binding_count += 1
    return {'sources':len(sources),'legacy_registers':len(data['legacy_registers']),
            'parameters':len(parameters),'model_bindings':binding_count,'open_gaps':len(data['open_gaps'])}


def cell(value):
    return str(value).replace('|','\\|').replace('\n',' ')


def link(path):
    return '['+path+'](../../'+path+')'


def render(data, counts):
    lines = ['# Registre des références et fidélité historique','',
        'Source canonique : [REFERENCE_REGISTRY.json](REFERENCE_REGISTRY.json). Index généré, versionné dans Git.',
        '',f'Consolidation du {data["updated_on"]} : **{counts["sources"]} sources**, {counts["legacy_registers"]} registres historiques préservés, {counts["parameters"]} paramètres/cibles reliés à {counts["model_bindings"]} valeurs de fichiers.',
        '', 'La date de consolidation ne signifie pas que tous les articles ont été relus. La profondeur et les dates de lecture connues sont indiquées par source. Une référence de structure, une mesure, un règlement, une hypothèse et une validation expérimentale ont des portées différentes.',
        '', '## Règles de calibration','']
    lines += [f'{i}. {rule}' for i,rule in enumerate(data['historical_fidelity_rules'],1)]
    lines += ['', '## Valeurs actuelles et niveau de preuve','',
        'Dans cette branche, III/IV sont ouvertes dans un banc local non classé ; V/VI restent en recherche. Cela ne vaut pas admission publique de ce candidat. Les paramètres ci-dessous sont contrôlés contre leurs fichiers, sans modifier les politiques physiques.',
        '', '| Élément | Valeur | Statut de preuve | Sources |','|---|---|---|---|']
    for p in data['parameter_evidence']:
        if isinstance(p['model_value'],dict):
            value = f'η ICE = {100*p["model_value"]["eta_ice"]:g} % ; PCI = {p["model_value"]["lhv_mj_per_kg"]:g} MJ/kg'
        elif isinstance(p['model_value'],list):
            value = '–'.join(str(x) for x in p['model_value'])+' °C'
        else:
            value = str(p['model_value'])+' '+p['unit']
        refs = ', '.join(f'[{id}](#{id})' for id in p['source_ids']) or 'Aucune mesure historique identifiée'
        lines.append(f'| {cell(p["label"])} | {cell(value)} | {STATUS[p["evidence_status"]]} | {refs} |')
    lines += ['', 'Le JSON stocke `eta_ice` comme fraction sans dimension ; le tableau l’exprime en %. Les PCI sont en MJ/kg. Aucun rapprochement de sources ne vaut identification historique ou admission du runtime.', '']
    for p in data['parameter_evidence']:
        lines += [f'- **{p["id"]}** — {p["scope"]} Fichiers : '+', '.join(link(path) for path in p['local_paths'])+'.']
    lines += ['', '## Points à compléter','']
    for gap in data['open_gaps']:
        tracked = f' [Suivi]({gap["issue"]}).' if gap['issue'] else ''
        lines.append(f'- **{gap["id"]}** — {gap["description"]}'+tracked)
    lines += ['', '## Plan de réutilisation pour le blueprint','',
        'Le contenu public pourra être construit depuis ce registre dans `'+data['blueprint_repository']+'`. Aucun changement du site ni déploiement n’est inclus ici.', '']
    for section in data['blueprint_outline']:
        lines.append(f'- **{section["section"]}** — {section["content"]}')
    lines += ['', 'Chaque chapitre doit relier sa source à la réduction de modèle, aux équations propres de Pitgun, aux paramètres, aux campagnes et à leur verdict. Les coefficients calibrés ne deviennent pas des mesures publiées.',
              '', '## Sources','']
    for s in data['sources']:
        lines += [f'### {s["id"]}','',f'**{s["title"]}** — {s["organization"]}.', '',f'[Source]({s["url"]})'+(f' · DOI `{s["doi"]}`' if s['doi'] else '')+'.',
            '', f'- Domaine / rôle : {", ".join(s["topics"])} / `{s["role"]}`.',
            f'- Usage dans Pitgun : {s["pitgun_use"]}', f'- Portée et limites : {s["limitations"]}',
            f'- Lecture : {s["review"]}']
        if s['review_dates']:
            lines.append('- Dates de lecture annotées : '+', '.join(s['review_dates'])+'.')
        else:
            lines.append('- '+s['review_dates_note'])
        if s['locator']:
            lines.append('- Repère : '+s['locator']+'.')
        meta = s['bibliography']
        if meta['publication_year'] is not None:
            lines.append('- Année de publication / volume : '+str(meta['publication_year'])+'.')
        if meta['online_year'] is not None:
            lines.append('- Première publication en ligne : '+str(meta['online_year'])+'.')
        if meta['reference_period']:
            lines.append('- Période ou objet historique : '+meta['reference_period']+'.')
        if meta['version']:
            lines.append('- Version documentaire : '+meta['version']+'.')
        for c in s['claims']:
            value=json.dumps(c['value'],ensure_ascii=False)
            lines.append(f'- Donnée `{c["id"]}` : {c["statement"]} = **{value} {c["unit"]}**. Conditions : {c["conditions"]}')
        if s['used_in']:
            lines.append('- Rapports liés : '+', '.join(link(path) for path in s['used_in'])+'.')
        if s['origin']=='new_candidate':
            lines.append('- Nouvelle piste enregistrée lors de cette consolidation ; aucune utilisation rétroactive attribuée aux anciennes campagnes.')
        lines.append('')
    lines += ['## Registres antérieurs et maintenance','',
        'Les quatre registres précédents restent inchangés. Le JSON canonique conserve leurs notices, identifiants et empreintes ; les lectures successives de FASTSim sont regroupées sous un identifiant avec alias.', '']
    lines += ['- '+link(x['path']) for x in data['legacy_registers']]
    lines += ['', 'Modifier le JSON canonique puis régénérer et vérifier hors ligne :','', '```sh',
        'python3 scripts/physics-reference-registry.py --write',
        'python3 scripts/physics-reference-registry.py --check', '```','',
        'Le contrôle vérifie identifiants, citations internes, fichiers, notices historiques inchangées, unités/conditions des données et valeurs liées aux politiques. Il ne prétend pas avoir vérifié tous les liens externes ni validé les valeurs physiques. Aucun accès réseau, calcul de GP ou service n’est requis.', '']
    return '\n'.join(lines)


def main():
    parser = argparse.ArgumentParser()
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--write',action='store_true')
    mode.add_argument('--check',action='store_true')
    args = parser.parse_args()
    data = read(REGISTRY)
    counts = validate(data)
    rendered = render(data,counts)
    if args.write:
        INDEX.write_text(rendered)
    elif not INDEX.exists() or INDEX.read_text()!=rendered:
        raise ValueError('Human index is stale; run --write')
    print(json.dumps({'passed':True,**counts,'network_calls':0,'new_simulations':0}))


if __name__=='__main__': main()
