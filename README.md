# Deep Belt

Vous quittez une station minière avec un récupérateur à crédit. À bord, la foreuse et la raffinerie partagent les mêmes radiateurs. À quai, le prix du minerai peut avoir changé depuis le dernier message reçu. Combien de tonnes faut-il rapporter pour repartir demain ?

**Deep Belt** est le nom de travail du dossier. Aphelion et Beltborn restent les deux titres favoris.

## Essayer le calcul de vol

Avec Rust stable et Cargo, depuis la racine du projet, simuler 100 000 km à 0,1 g.

```sh
cargo run --locked -- 100000 --gravite 0.1
cargo test --locked
```

Résultat attendu pour ce vol idéal avec freinage à mi-parcours, 5,61 h et 9,90 km/s au retournement. Ce calcul est le premier outil de conception du jeu. La première mission jouable est spécifiée ci-dessous.

## Dossier de conception

Commencer par les [directives permanentes](AGENTS.md) et [l’architecture cible](docs/architecture/README.md). Les [demandes d’évolution](docs/architecture/evolutions.md) décrivent les besoins communs aux jeux. Le [contrat des contenus](docs/architecture/contenus.md) précise les scénarios, les règles et les futurs éditeurs.

- [Univers, factions et carrières](docs/specs/univers.md)
- [Première sortie minière et critères de réussite](docs/specs/mission.md)
- [Navigation, vaisseau et gestion thermique](docs/specs/physique.md)
- [Extraction, marchés, information et exploration](docs/specs/monde.md)
- [Physique et horloge de Moteur_commun](docs/architecture/moteur.md)
- [Contrôles du modèle commun](docs/exigences.md)

## Organisation

`src/lib.rs` expose la simulation. `src/navigation.rs` calcule le vol. `src/main.rs` fournit le terminal et `tests/` vérifie le programme compilé.

Le moteur physique prévu est `../Moteur_commun`. Son horloge pilote déjà un essai de vol dans un paquet Cargo séparé. Pour le rejouer avec les deux dossiers côte à côte, lancer `cargo test --manifest-path integration/moteur/Cargo.toml --locked`.

Projet généré avec Copier depuis `../modeles-projets`, modèle Rust v1.1.0, niveau 3. Exécuter `scripts/ci.sh controles` pour le formatage, Clippy et les tests. Le script complet demande aussi cargo-llvm-cov et cargo-deny.

## Licence

Copyright (C) 2027 Cédric Lacharmoise. Code publié sous licence [GPL-3.0](LICENSE) (`GPL-3.0-or-later`).
