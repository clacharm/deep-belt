---
nom: Deep Belt
resume: Jeu de simulation spatiale : prospection minière et commerce dans un système solaire en mouvement.
categorie: application de bureau
etat: en développement
niveau: 3
version: 0.1.0
prochaine_etape: choisir la hauteur d’approche d’un astéroïde, avec relief et détection d’obstacle.
verifie_le: 2027-01-02
---

# Deep Belt : fiche d'état

## À quoi il sert

Quitter une station, extraire du minerai, rentrer et payer la révision du vaisseau. La boucle se joue du départ au paiement.

## Où il en est

**Fait** : calcul de vol en ligne de commande, essai du calendrier de vol avec le moteur Simwright, premier catalogue de matériaux, soute dont la capacité se modifie sans recompiler, premier scénario en fichier, vol piloté vers un astéroïde en mouvement, en trois phases et avec le propergol compté, plans automatiques (durée, propergol, coût, confort), pilote automatique près d’un lieu (tenir la position, orbiter, changer de distance), robots miniers avec batterie, usure et entretien, achat de plusieurs robots, vente de la cargaison, révision et échéance à payer, arrivages au hasard au quai, six astéroïdes à visiter, robots visibles et vue rapprochée, fenêtre 3D avec vue extérieure, cabine et calculateur de vol, spécifications, textes en français et en anglais.

**Reste à faire** : les étapes suivantes de [la liste des demandes](specs/pilotage.md) : approche, système solaire réel, raffinage, sites autonomes. Le clavier et la souris n’ont pas encore été essayés dans la vraie fenêtre.

## Technique

Rust 1.89 au minimum, édition 2024, avec `clap` et `toml`. La fenêtre, dans `client/`, utilise Bevy 0.20 et demande Rust 1.97.1. Le jeu utilise `simwright`, de [Simwright](https://github.com/clacharm/simwright), à une révision fixée dans `Cargo.toml`.

## Lancer et tester

`cargo run --locked -p deep-belt-client` ouvre la fenêtre (ajouter `-j 2` si la mémoire est limitée). `cargo run --locked -- 100000 --gravity 0.1`, `cargo run --locked -- validate content`, `cargo test --locked`, et `scripts/ci.sh` pour tous les contrôles.

## Dépôts et mise en service

Dépôt public : [clacharm/deep-belt](https://github.com/clacharm/deep-belt). Aucune version publiée.

## Documents

| Document | Présent |
|---|---|
| README | oui, [README.md](../README.md), en anglais |
| CHANGELOG | oui, [CHANGELOG.md](../CHANGELOG.md), en anglais |
| CONTRIBUTING | oui, [CONTRIBUTING.md](../CONTRIBUTING.md), en anglais |
| LICENSE | oui, GPL-3.0-or-later |

## Points à surveiller

- Le titre est provisoire.

## Historique de la fiche

- 2027-01-01 : création.
