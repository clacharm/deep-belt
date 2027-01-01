# Physique et temps simulé avec Moteur_commun

Deep Belt s’appuie sur le projet Rust voisin [Moteur_commun](https://github.com/clacharm/moteur-commun/blob/main/README.md) pour sa simulation physique. Le moteur est en phase 1. Son espace de travail fournit déjà deux bibliothèques utilisables sans interface graphique.

| Composant | Responsabilité actuelle |
| --- | --- |
| sim_core | Dates en nanosecondes depuis le début du scénario, durées et agenda déterministe |
| sim_engine | Avance du temps, activation des systèmes et émission des événements périodiques |
| Deep Belt, src/navigation.rs | Calcul analytique de référence pour un transfert symétrique |
| Deep Belt, integration/moteur/ | Vérification du calendrier de vol avec le moteur commun |

## Surface vérifiée en phase 1

Le [manifeste](https://github.com/clacharm/moteur-commun/blob/main/Cargo.toml) déclare sim_core et sim_engine. Le [noyau](https://github.com/clacharm/moteur-commun/blob/main/crates/sim_core/src/lib.rs) ordonne les phases Completion, Command, System puis Start. La [façade](https://github.com/clacharm/moteur-commun/blob/main/crates/sim_engine/src/lib.rs) expose Engine::new, register, submit, step, drive et run_until. La seule commande actuelle est SetEnabled. Les faits disponibles sont Tick, EnabledChanged et ScheduleExhausted.

Le test consomme sim_engine par chemin Cargo et utilise les types temporels réexportés. Le rappel de run_until collecte des faits. Les deux Tick restent périodiques au-delà de l’arrivée si on poursuit cet essai. Pour un vrai trajet, voir [A2 et la replanification](evolutions.md#a2--commandes-et-échéances-ponctuelles).

La [spécification commune](https://github.com/clacharm/moteur-commun/blob/main/docs/specifications.md) envisage sim_units, sim_resources, sim_industry, sim_logistics, sim_economy, sim_agents, sim_energy, sim_thermal et sim_persistence. Examiner sim_content et sim_scenario pour les données, sim_generation, sim_voxel et sim_orbital pour le monde, puis sim_hydrodynamics pour les besoins sous-marins. Vérifier ces pistes avant de créer des modules équivalents. Le calcul actuel sert de référence analytique. La bibliothèque de partie appellera directement le moteur indépendamment du client.

## Essai entre les deux dépôts

Conserver Deep_belt et Moteur_commun côte à côte. Depuis Deep_belt, exécuter la commande suivante.

```sh
cargo test --manifest-path integration/moteur/Cargo.toml --locked
```

Le test convertit le demi-temps de vol en nanosecondes et enregistre un système périodique pour la durée du trajet. Les deux premières échéances représentent le retournement et l’arrivée. Une avance directe et 60 avances successives doivent produire les mêmes dates. La racine Cargo du jeu reste autonome pour les contrôles courants.

## Évolution prévue

À mesure que le moteur commun accueille les lois physiques partagées, raccorder les unités, l’intégration des mouvements, les forces et les bilans d’énergie à son API. Conserver le vol analytique comme cas de référence. Pour une interception réelle, recalculer la trajectoire après changement de masse ou de poussée et invalider les anciennes échéances.

Deep Belt définit les caractéristiques des vaisseaux, les consignes de poussée, les seuils de protection, les droits miniers, les marchés et les informations connues de chaque agent. Le futur client graphique transmet les commandes et affiche les observations. Le choix du rendu 3D reste ouvert.

Pour le forage, une commande porte la cible, les coordonnées locales et la date. La simulation vérifie portée, soute et température puis communique la masse extraite et les volumes modifiés au client. Comparer à terme les journaux de vol et de forage à plusieurs fréquences d’affichage.
