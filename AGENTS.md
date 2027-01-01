# Directives permanentes de Deep Belt

Lire [l’architecture](docs/architecture/README.md), [le contrat moteur](docs/architecture/moteur.md) et [les règles de contenu](docs/architecture/contenus.md) avant toute évolution. Ces choix s’appliquent aux contributions futures. Consigner les changements de décision et leur justification.

1. Classer chaque besoin de A à G selon l’architecture. Pour connaître le moteur, lire son [guide d’utilisation](https://github.com/clacharm/simwright/blob/main/docs/USING.md) et son [index de l’API](https://github.com/clacharm/simwright/blob/main/docs/API.md), à la révision fixée dans `Cargo.toml`. Inutile de relire son code. Distinguer une API livrée d’une intention de feuille de route.
2. Réutiliser les bibliothèques Rust du moteur. Toute lacune générique passe par une [demande documentée](docs/architecture/evolutions.md) avec contrat, impacts interjeux et test. Seuls des doubles provisoires identifiés, isolés et remplaçables sont admis en attendant. Aucun contenu de jeu dans le moteur.
3. Garder la simulation exécutable sans fenêtre ni Bevy. Les clients lisent des projections et soumettent des commandes validées. Préserver le déterminisme, la reprise et le rejeu.
4. Externaliser les contenus et scénarios en TOML versionné. Séparer définitions immuables, instances et traductions. Partager lecture, écriture, validation et métadonnées entre jeu, terminal et éditeurs.
5. Pour chaque type livré, fournir schéma, unités, contraintes, exemple fonctionnel, documentation et tests de chargement valides et invalides. Vérifier les changements de données sans recompilation.
6. Actualiser le contrat d’intégration, les critères de recette et les décisions. Lancer scripts/ci.sh controles.

## Suivi du projet

- À la reprise, lire `apmp resume`, contrôler la branche et examiner les modifications locales.
- Après chaque étape cohérente vérifiée, relire le diff et créer un commit ciblé en anglais. Conserver les changements indépendants dans des commits distincts.
- Consigner les décisions durables et leurs motifs dans la documentation du dépôt. Actualiser la mémoire locale APMP à chaque jalon et en fin de session avec le commit, les contrôles, les blocages et la prochaine action. Vérifier avec `apmp validate`.
