# Physique et temps simulé avec Moteur_commun

Deep Belt s’appuie sur le projet Rust voisin [Moteur_commun](../../../Moteur_commun/README.md) pour sa simulation physique. Le moteur est en phase 1. Son espace de travail fournit déjà deux bibliothèques utilisables sans interface graphique.

| Composant | Responsabilité actuelle |
| --- | --- |
| sim_core | Dates en nanosecondes depuis le début du scénario, durées et agenda déterministe |
| sim_engine | Avance du temps, activation des systèmes et émission des événements périodiques |
| Deep Belt, src/navigation.rs | Calcul analytique de référence pour un transfert symétrique |
| Deep Belt, integration/moteur/ | Vérification du calendrier de vol avec le moteur commun |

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
