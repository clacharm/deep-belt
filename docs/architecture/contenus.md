# Contrat proposé pour les données éditables

## Une source par définition

Retenir TOML pour les contenus humains, scénarios, campagnes et manifestes. Prévoir Serde pour la lecture typée et une représentation conservant commentaires et mise en forme pour les modifications ciblées. Réserver JSON aux échanges avec les outils, avec les grands entiers sous forme de chaînes décimales si nécessaire. Soumettre tout usage de RON à un cas concret qui justifie un format supplémentaire.

Rust expose les comportements, leurs paramètres autorisés et leurs invariants. Charger les fichiers au démarrage depuis des racines configurables. Toute modification d’un objet, d’une recette, d’une machine ou d’un scénario utilisant les comportements connus doit fonctionner à la prochaine ouverture avec le même exécutable.

| Ensemble proposé | Contenus |
| --- | --- |
| Matières et industrie | Ressources, matériaux, propriétés physiques, objets, composants, produits finis, machines, bâtiments, recettes, chaînes et capacités de stockage |
| Équipements et monde | Transports, coques, stations, modules, équipements, énergie, thermique, étoiles, corps, orbites et géologie |
| Sociétés | Métiers, compétences, profils, besoins, organisations, technologies, arbres de recherche et paramètres économiques |
| Règles | Difficultés, équilibrage, missions, événements, objectifs, victoires et défaites |
| Présentation | Textes, traductions, références aux modèles, textures et sons |

## Paquets, identité et résolution

Chaque paquet déclare identifiant, version, auteur, description, version minimale du moteur, dépendances et plages compatibles, définitions fournies et surcharges autorisées. Le profil de partie fixe les versions sélectionnées. Refuser les dépendances manquantes, cycles et conflits de versions. Trier topologiquement puis par identifiant de paquet pour les égalités. Une surcharge doit nommer sa cible, les champs autorisés et son prédécesseur si plusieurs modifications touchent le même champ. Rejeter les collisions ambiguës.

Chaque définition porte une version de schéma et un identifiant unique de forme espace:nom. Chaque segment commence par une lettre minuscule ASCII puis accepte lettres minuscules, chiffres et soulignements. Les références persistantes utilisent cet identifiant. Le libellé traduit est une référence distincte. Un déplacement de fichier ou un tri dans l’éditeur conserve toutes les relations. Les index internes typés sont reconstruits au chargement.

### Formats livrés

Le dossier `content/` contient plusieurs sortes de fichiers, une par dossier, lus par `src/content.rs`. `deep-belt validate [DOSSIER]` les vérifie. Les paquets, les surcharges et le reste du contenu des scénarios décrits dans ce document restent à faire.

**Matériaux**, dans `content/materials/*.toml`. Le format est celui de `simwright::content`. Les recettes du moteur y sont aussi acceptées.

```toml
schema_version = 1

[[resources]]
id = "space:iron_ore"
unit = "kilogram"
quantum_mg = 1_000_000
```

Une unité de stock vaut `quantum_mg` milligrammes, ici 1 kg. Une ressource comptée à la pièce n’a pas de masse : la soute ne l’accepte pas encore.

**Vaisseaux**, dans `content/ships/*.toml`, un par fichier.

```toml
schema_version = 1
id = "space:ecope"
cargo_capacity_kg = 20_000
dry_mass_kg = 24_000
engine = "space:worn_engine"
tank = "space:small_tank"
couch = "space:plain_seats"
```

| Propriété | Règle de lecture |
| --- | --- |
| schema_version | Entier obligatoire, refuser une version inconnue |
| id | Identifiant stable de définition de vaisseau, obligatoire |
| cargo_capacity_kg | Entier strictement positif en kilogrammes, tous matériaux confondus, conversion contrôlée vers la quantité du moteur |
| dry_mass_kg | Entier strictement positif en kilogrammes, masse sans équipement, ni propergol, ni cargaison |
| engine, tank, couch | Identifiants du moteur, du réservoir et des couchettes d’origine |

Tous les champs sont obligatoires et un champ inconnu est refusé.

**Équipements**, un par fichier, lus par `src/equipment.rs`. Chacun a `schema_version`, `id` et `mass_kg`, et ses propres champs, tous entiers et strictement positifs.

| Dossier | Champ | Sens |
| --- | --- | --- |
| `content/engines/` | thrust_n | Poussée maximale, en newtons |
| `content/engines/` | exhaust_m_s | Vitesse d’éjection : plus elle est grande, moins le moteur consomme |
| `content/tanks/` | propellant_kg | Propergol contenu dans le réservoir plein |
| `content/couches/` | sustained_milli_g | Accélération supportée longtemps, en millièmes de la pesanteur terrestre |
| `content/robots/` | load_kg, trip_minutes, trip_w | Minerai rapporté par trajet, durée d’un aller-retour et puissance utilisée |
| `content/robots/` | battery_wh, charge_w | Énergie de la batterie pleine, au moins un trajet, et puissance de la recharge à bord |
| `content/robots/` | trips_before_failure | Trajets entre deux entretiens. Au-delà, le robot est en panne |
| `content/robots/` | service_minutes, service_parts_kg | Durée de l’entretien, et pièces de rechange usées |
| `content/robots/` | repair_minutes, repair_parts_kg | De même pour la réparation après une panne |
| `content/ships/` | robot, robot_bays | Robot fourni avec le vaisseau, et robots que la baie peut porter, celui-ci compris (de 1 à 9) |
| `content/robots/` | parts_kg | Pièces de rechange à bord quand la réserve est pleine, comme au départ |

Le propergol est le matériau `space:propellant`, compté au kilogramme. Les pièces de rechange sont le matériau `space:spare_parts`. Ces deux identifiants sont réservés par le jeu.

**Systèmes**, dans `content/systems/*.toml`, un par fichier, lus par `src/system.rs`.

```toml
schema_version = 1
id = "space:belt"
star_mu_km3_s2 = 132_712_440_018

[[bodies]]
id = "space:sillage"
kind = "station"
position_km = [404_000_000, 0, 0]
velocity_m_s = [0, 18_124, 0]
radius_m = 250
parking_m = 900
density_kg_m3 = 300
deposits = [{ material = "space:ice", mass_kg = 30_000 }]
```

| Propriété | Règle de lecture |
| --- | --- |
| star_mu_km3_s2 | Paramètre gravitationnel de l’étoile, entier strictement positif |
| kind | `station` ou `asteroid` |
| position_km, velocity_m_s | Trois entiers, par rapport à l’étoile, à la date zéro. L’orbite doit être fermée |
| radius_m | Rayon du lieu |
| parking_m | Distance entre le centre et un vaisseau à l’arrêt, supérieure à `radius_m` |
| density_kg_m3 | Densité moyenne. Avec le rayon, elle donne la gravité du lieu, donc la vitesse de ses orbites |
| deposits | Ce qu’un robot peut extraire, liste vide admise. Chaque matériau une fois, masse strictement positive |

Position et vitesse suffisent à définir l’orbite. Une description par éléments orbitaux pourra s’ajouter.

**Scénarios**, dans `content/scenarios/*.toml`, un par fichier, lus par `src/scenario.rs`.

```toml
schema_version = 1
id = "space:first_trip"
system = "space:belt"
station = "space:sillage"
ship = "space:ecope"
propellant_kg = 10_000
hour_credits = 8
cargo = [{ material = "space:ice", mass_kg = 500 }]

[money]
credits = 3_000
debt = 12_000
payment = 500
payment_hour = 96
overhaul = 800
goal = 3_500

[deliveries]
shortest_hours = 20
longest_hours = 60
lots = [{ material = "space:iron_ore", least_kg = 5_000, most_kg = 15_000, weight = 1 }]

[[robots]]
model = "space:worn_robot"
credits = 900

[[dock]]
material = "space:iron_ore"
capacity_kg = 40_000
initial_kg = 10_000
credits_t = 120
```

| Propriété | Règle de lecture |
| --- | --- |
| system | Identifiant d’un système existant |
| station | Lieu de départ, une station de ce système. Le quai s’y trouve |
| ship | Identifiant d’un vaisseau existant |
| propellant_kg | Propergol au départ, de zéro à la capacité du réservoir |
| hour_credits | Coût d’une heure de vol, strictement positif, pour comparer les vols. Il n’est pas prélevé |
| money | `credits` et `debt` au départ. `payment` : première échéance, au plus `debt`, prélevée à l’heure `payment_hour` (de 1 à 1 000 000). `overhaul` : prix de la révision. `goal` : argent à posséder, révision et échéance payées. `overhaul` et `goal` strictement positifs |
| cargo | Cargaison de départ, liste vide admise. Chaque matériau une fois, masse strictement positive. Le total tient dans la soute |
| robots | Robots à vendre au quai, liste vide admise. `model` : un robot existant. `credits` : prix strictement positif. Chacun est livré chargé, avec ses pièces |
| seed | Graine des tirages, zéro par défaut. La même graine redonne les mêmes arrivages |
| deliveries | Facultatif. Arrivages au quai : délai entre deux, en heures, et lots possibles. `weight` : fréquence relative, de 1 à 1000. Ce qui n’entre pas est perdu |
| robot_deliveries | Facultatif. De même pour les robots à vendre, avec `model`, `least_credits` et `most_credits`. Le marché en garde cinq au plus |
| dock | Stocks du quai. `hourly_use_kg`, facultatif : ce que la station consomme par heure. Chaque matériau une fois, `capacity_kg` strictement positif, `initial_kg` entre zéro et `capacity_kg`. `credits_t` : prix d’une tonne, strictement positif, à l’achat comme à la vente |

Les masses sont des kilogrammes entiers, multiples de l’unité de stock du matériau. Les références se contrôlent une fois les matériaux et les vaisseaux valides. La date initiale s’ajoutera avec le module qui l’utilise.

**Nom affiché.** Décision du 01/01/2027 : la clé du texte dans `locales/` est l’identifiant de la définition. Le champ `name_key` envisagé au départ est abandonné, car le format des ressources du moteur ne l’accepte pas et une seule règle vaut pour tous les contenus. Les langues sont incluses dans le programme : un matériau ajouté sans recompiler fonctionne, mais son nom traduit attend la version suivante.

Une instance de L’Écope contient une identité de partie distincte, la référence de définition, sa position, son propriétaire et les identifiants de ses modules. Les instances de modules portent température, usure, état, inventaire et cycle en cours. Plusieurs exemplaires partagent la même définition immuable, y compris puissance, durée de vie, entretien et recettes compatibles.

## Du générateur à la sauvegarde

1. **Générer** à partir d’une graine, de flux indépendants, d’une version d’algorithme et de paramètres externes. Produire des identifiants stables pour les corps, orbites et infrastructures. Conserver les paramètres et le résultat matérialisé pour permettre l’édition.
2. **Éditer** les définitions ou les conditions initiales. Une surcharge locale cible un identifiant et un champ déclaré modifiable. Construire une vue propre au scénario. Appliquer les changements après résolution des paquets et avant validation finale. Refuser les modifications d’identité.
3. **Enregistrer le scénario** avec version de schéma, nom et description traduisibles, auteur, version éditoriale, difficulté, paquets requis, date initiale, graine et monde. Inclure système stellaire, politique, économie, organisations et relations, populations, agents, bâtiments, infrastructures, ressources et stocks, technologies, contraintes, calendrier, objectifs principaux et secondaires, victoire et défaite. Référencer les définitions par identifiant.
4. **Reproduire** depuis les données matérialisées. Vérifier qu’un déplacement manuel d’astéroïde persiste après réouverture et que la partie redémarre avec la même orbite à la même époque. Une campagne décrit l’enchaînement des scénarios, les embranchements et les seules données transférables.
5. **Sauvegarder** à une date clôturée. Conserver version du format, scénario et révision, paquets et versions, références et définitions résolues, surcharges, horloge, engagements, instances, messages, agenda, modifications voxel, flux aléatoires et position du journal. Vérifier les versions avant restauration. Exiger une migration explicite ou refuser la reprise en expliquant le conflit.

## Règles déclaratives

Une règle possède un identifiant, un déclencheur, une condition composée, une liste ordonnée d’actions, une priorité, une fréquence, une probabilité, un délai et une politique de répétition. Valeurs proposées en cas d’omission de paramètres facultatifs, priorité 0, probabilité 1, délai nul, exécution unique. Exiger une période strictement positive pour toute répétition périodique.

Les prédicats AND et OR acceptent une liste non vide et NOT un prédicat unique. Prévoir date, franchissement de stock ou de température, panne, production cumulée, découverte, compétence et solde. Distinguer une transition de seuil d’une condition qui reste vraie. Évaluer les objectifs et événements avec la même bibliothèque.

Exemple de mission. À réception d’une alerte thermique, si la foreuse fonctionne ET que la température dépasse la limite ET qu’aucune réparation n’est active, demander l’arrêt et prévenir l’équipage. Après refroidissement, présenter la reprise au joueur. Une deuxième alerte identique doit respecter la règle de répétition.

Les actions autorisées passent par les commandes validées du moteur pour transférer des ressources, créer une instance, modifier un paramètre autorisé, déclencher une mission, notifier, débloquer une technologie, programmer un événement, modifier une relation ou conclure la partie. Journaliser les refus. Exposer uniquement un catalogue d’opérateurs déclarés. Réexaminer le besoin de script après observation d’un cas inexprimable.

Conserver l’ordre du moteur par date et phase. À phase égale, proposer priorité croissante, identifiant stable puis séquence. Une réaction immédiate vise une phase ultérieure encore ouverte ou la prochaine date admissible. Rejeter les cycles immédiats détectables au chargement. Borner le nombre de réactions par date et la profondeur causale. En cas de dépassement, suspendre avec trace des règles impliquées. Fixer la version des tirages et enregistrer leur état.

## Même validation pour les auteurs et le jeu

Le catalogue partagé expose les types, les champs, les unités, les bornes, les valeurs par défaut, l’aide traduisible, les références compatibles et les droits de modification. Générer les schémas et formulaires depuis ces métadonnées. Prévoir des éditeurs de ressources, matériaux, machines, recettes, bâtiments, personnages, technologies, cartes, scénarios, missions, événements et campagnes. Le terminal, les éditeurs et le jeu appellent les mêmes opérations de lecture, modification, validation, écriture et simulation d’essai accélérée.

Ordre attendu du validateur autonome, sans création d’une partie jouable.

1. Analyser la syntaxe et conserver les positions. Vérifier l’enveloppe de version pour choisir le lecteur.
2. Vérifier types, champs inconnus, unités, signes, plages, dépassements et valeurs par défaut.
3. Indexer toutes les définitions puis résoudre les références, leur type et les dépendances en ordre stable.
4. Vérifier la cohérence métier après surcharge, les versions compatibles et les conditions de démarrage. Par exemple, refuser un scénario qui charge 21 t dans une soute de 20 t.
5. Rassembler les diagnostics indépendants, triés par fichier et propriété, et retourner un code d’échec en présence d’erreurs.

Exemple de diagnostic attendu pour une surcharge de capacité.

```text
scenarios/sillage.toml:12:8  overrides[0].cargo_capacity_kg
Valeur -20 kg refusée. La capacité doit être strictement positive.
Pour une soute de 20 tonnes, saisir 20000 kg.
```

Chaque nouveau type rejoint le catalogue avec schéma versionné, documentation, exemples chargeables, valeurs par défaut pertinentes et tests positifs et négatifs. Vérifier l’aller-retour avec commentaires, les fichiers permutés, la référence manquante, le mauvais type de cible, la surcharge concurrente et la version future. Un éditeur doit pouvoir présenter tous ces diagnostics sans réimplémenter une contrainte.
