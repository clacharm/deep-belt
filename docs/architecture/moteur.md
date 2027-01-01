# Physique et temps simulé avec Simwright

Deep Belt s’appuie sur [Simwright](https://github.com/clacharm/simwright) pour sa simulation. Pour connaître le moteur, lire son [guide d’utilisation](https://github.com/clacharm/simwright/blob/main/docs/USING.md) et son [index de l’API](https://github.com/clacharm/simwright/blob/main/docs/API.md), à la révision fixée dans `Cargo.toml`. Inutile de relire son code.

| Composant | Responsabilité actuelle |
| --- | --- |
| sim_core | Dates en nanosecondes depuis le début du scénario, durées et agenda déterministe |
| sim_engine | Avance du temps, activation des systèmes et émission des événements périodiques |
| sim_content | Lecture des ressources et recettes en TOML, diagnostics |
| sim_resources | Stocks, réservations et transferts |
| Deep Belt, src/content.rs | Lecture des vaisseaux, réunion de tous les contenus |
| Deep Belt, src/scenario.rs | Lecture des scénarios |
| Deep Belt, src/system.rs | Étoile, lieux et mouvement de Kepler |
| Deep Belt, src/flight.rs | Plan de vol vers un lieu en mouvement |
| Deep Belt, src/game.rs | Partie : horloge et stocks du moteur, quai, vaisseau, vol en cours |
| Deep Belt, src/cargo.rs | Soute partagée entre les matériaux |
| Deep Belt, src/navigation.rs | Calcul analytique de référence pour un transfert symétrique |
| Deep Belt, tests/flight_calendar.rs | Vérification du calendrier de vol avec le moteur Simwright |

## Surface utilisée

Le jeu déclare la seule dépendance `simwright`, à une révision fixée dans `Cargo.toml`. Il utilise `localization` pour les textes et `engine` dans l’essai de vol. `content` et `units` servent à lire les matériaux (`src/content.rs`), `resources` à tenir la soute (`src/cargo.rs`). `industry` est disponible pour le forage et le raffinage.

Le rappel de run_until collecte des faits. Les deux Tick restent périodiques au-delà de l’arrivée si on poursuit cet essai. Un vrai vol (`src/game.rs`) prend trois rendez-vous, coupure du moteur, freinage et arrivée, avec `Engine::schedule`, et les annule si le pilote change de cap.

La [spécification commune](https://github.com/clacharm/simwright/blob/main/docs/specifications.md) envisage sim_units, sim_resources, sim_industry, sim_logistics, sim_economy, sim_agents, sim_energy, sim_thermal et sim_persistence. Examiner sim_content et sim_scenario pour les données, sim_generation, sim_voxel et sim_orbital pour le monde, puis sim_hydrodynamics pour les besoins sous-marins. Vérifier ces pistes avant de créer des modules équivalents. Le calcul actuel sert de référence analytique. La bibliothèque de partie appellera directement le moteur indépendamment du client.

## Essai de vol avec l’horloge du moteur

```sh
cargo test --locked --test flight_calendar
```

Le test convertit le demi-temps de vol en nanosecondes et enregistre un système périodique pour la durée du trajet. Les deux premières échéances représentent le retournement et l’arrivée. Une avance directe et 60 avances successives doivent produire les mêmes dates.

## Évolution prévue

À mesure que le moteur Simwright accueille les lois physiques partagées, raccorder les unités, l’intégration des mouvements, les forces et les bilans d’énergie à son API. Conserver le vol analytique comme cas de référence. Pour une interception réelle, recalculer la trajectoire après changement de masse ou de poussée et invalider les anciennes échéances.

Deep Belt définit les caractéristiques des vaisseaux, les consignes de poussée, les seuils de protection, les droits miniers, les marchés et les informations connues de chaque agent. Le futur client graphique transmet les commandes et affiche les observations. Le rendu 3D utilise Bevy, dans `client/`.

Pour le forage, une commande porte la cible, les coordonnées locales et la date. La simulation vérifie portée, soute et température puis communique la masse extraite et les volumes modifiés au client. Comparer à terme les journaux de vol et de forage à plusieurs fréquences d’affichage.
