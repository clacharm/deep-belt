# Architecture cible de Deep Belt

Décision initiale pour la famille Rust. L’usine des lutins et Deep Belt partagent la simulation générique de Simwright, nom de travail simulation-engine. La déclinaison sous-marine est envisagée. Les intitulés de modules ci-dessous expriment des responsabilités proposées. Voir [l’inventaire vérifié](moteur.md), les [demandes au moteur](evolutions.md) et les [contrats de données](contenus.md).

## Partir des décisions du joueur

| Décision à Sillage | Données et calculs spatiaux | Garanties demandées au moteur |
| --- | --- | --- |
| Acheter une orbite avant le départ | Incertitude, date du relevé, visibilité sur la carte | Paiement et acquisition indivisibles, connaissance propre à l’agent |
| Réserver le retour | Éphémérides, masse variable, profil de poussée et freinage | Unités, réservation de propergol, échéances révisables |
| Forer ou refroidir | Roche réellement accessible, rendement de l’outil et surface rayonnante | Stockage, énergie, chaleur, panne et maintenance sur le même intervalle |
| Rentrer à moitié plein | Recalcul d’interception et marge avant l’échéance | Temps commun, marchandises en transit, consommation de l’équipage |
| Vendre en concurrence | Offre connue, délai du message, règlement du quai | Arbitrage atomique des stocks, fonds et contrats |
| Poursuivre après une interruption | Géométrie excavée, trajectoire active, messages en vol | Instantané cohérent, agenda, journal et reprise déterministe |

La première sortie teste ces frontières avec un seul vaisseau. Une flotte ajoute des instances et des commandes. Elle doit conserver les mêmes règles de réservation, de paiement et de connaissance pour le joueur et ses concurrents.

## Sens des dépendances

```mermaid
flowchart TD
    CLI[Terminal] --> Partie
    Entrees[Entrées] --> UI[Interface] --> Partie
    Vue[Rendu 3D] -->|lit les observations| Partie
    Editeurs[Éditeurs et outils] --> Donnees[Lecture, écriture, schémas et validation]
    Editeurs -->|essai sans fenêtre| Partie
    Partie --> Scenarios[Assemblage du scénario]
    Scenarios --> Donnees
    Partie --> Spatial[Extensions spatiales]
    Partie --> Commun[Simwright Rust]
    Spatial --> Commun
```

La bibliothèque de partie assemble les modules et conserve les liens entre leurs identifiants. Le moteur détient les stocks, l’agenda et les écritures. Les extensions détiennent les trajectoires, la roche restante et les signaux en transit. Une lecture retourne un état observable daté. Un outil de diagnostic peut demander une vue complète réservée à l’analyse. L’interface d’un équipage distant n’obtient que les observations reçues.

## Classement obligatoire A à G

| Classe | Responsabilité | Exemple |
| --- | --- | --- |
| A | Simwright | Transférer une quantité réservée, journaliser le résultat |
| B | Extension de simulation | Déterminer le prochain rendez-vous orbital ou le volume foré |
| C | Contenu externe | Poussée nominale, courbe de dégradation, matériau, tarif de révision |
| D | Scénario | Usure initiale de L’Écope, créancier, stocks et échéance |
| E | Représentation | Générer les maillages visibles et dessiner les trajectoires |
| F | Interface et interactions | Transformer une sélection ou une saisie en demande de manœuvre |
| G | Outils et édition | Inspecter les références, éditer les orbites, rejouer une panne |

Une fonctionnalité peut traverser plusieurs classes. Pour un radiateur, la puissance évacuée dans le vide dépend de la géométrie et de l’environnement spatial (B), les coefficients viennent du matériau (C), la panne initiale du scénario (D), le bilan thermique du moteur (A). Les commandes d’arrêt et la visualisation utilisent F et E.

## Frontières des extensions

- **Navigation**. Séparer propagation gravitationnelle et orbitale, résolution d’interception, propulsion, consommation et plan de manœuvres. Conserver les éphémérides en unités SI et le repère local pour l’approche. Évaluer les futures bibliothèques orbitales communes avant tout intégrateur.
- **Univers**. Générer systèmes, étoiles, planètes, satellites et astéroïdes en définitions éditables. Une orbite décrite par ses éléments et son époque doit pouvoir remplacer une orbite générée.
- **Volumes**. Isoler stockage voxel, topologie, modifications et requêtes de voisinage. La géologie, les sondages et la sélection du minerai relèvent du jeu. Rendre les maillages à partir des volumes validés. Une partie sans rendu peut creuser exactement les mêmes galeries.
- **Construction**. Assembler vaisseaux et stations par connecteurs compatibles. Transmettre au moteur les capacités, recettes et flux résultants. Une modification de masse invalide les prévisions concernées.
- **Habitats**. Prévoir un module indépendant de compartiments, interfaces et avaries. Le milieu extérieur fournit les pressions, échanges de chaleur et dangers. Deep Belt ajoute vide, radiations, décompression et exposition. Voir la comparaison sous-marine dans les demandes.
- **Communications**. Calculer le délai de propagation entre corps mobiles. Distinguer émission, livraison et exécution. Le moteur conserve la mémoire et les estimations de chaque agent. La politique de divulgation des passages appartient au jeu.

## Ligne de commande et clients

Cible de conception pour le terminal, encore à développer. Chaque opération doit fonctionner sans serveur graphique ni dépendance à Bevy. Le terminal actuel estime un vol et vérifie les contenus (`validate`). Le test séparé vérifie l’horloge.

| Commande envisagée | Entrée et résultat |
| --- | --- |
| validate | Vérifier tous les paquets, scénarios, campagnes et traductions, sortir en erreur en cas de rejet |
| new | Résoudre un scénario et créer une partie à sa date initiale |
| run | Charger une partie, soumettre des commandes datées, avancer jusqu’à une date et sauvegarder |
| inspect | Lire les stocks, la trajectoire, les comptes et les événements sans avancer le temps |
| replay | Repartir d’une image et d’un journal et comparer à une date commune |

Bevy est retenu pour la fenêtre, les entrées et le rendu. Décision de Cédric du 01/01/2027. Le paquet séparé `client/` traduit les touches en ordres, lit l’état de la partie et l’affiche. Il ne contient aucune règle du jeu, et la simulation ne dépend pas de lui. Le vaisseau y reste à l’origine de la scène, pour garder des positions précises de près. Les formes, la taille apparente du Soleil et la rotation des lieux ne sont que de la représentation. Aucune cadence d’image ne commande la consommation. Commencer par des modules Rust et extraire un paquet Cargo lorsque son autonomie ou un deuxième consommateur le justifie.

## Ordre de livraison et critères

1. **Acquis**. Calcul rectiligne et essai de deux échéances avec le moteur voisin. Les deux appels périodiques servent de repères de test.
2. **Catalogue et validation**. Convenir du contrat partagé avec l’usine. Charger une ressource, un vaisseau et un scénario. Modifier la soute dans un fichier et relancer le même binaire. Refuser un doublon et une unité erronée. Livré le 01/01/2027.
3. **Vol piloté**. Après disponibilité des commandes nécessaires, démarrer à Sillage et intercepter une cible mobile. Une modification de masse annule la prévision obsolète. Vérifier le résultat en avance directe et découpée. Livré le 01/01/2027, sans le propergol.
4. **Sortie complète**. Rejouer les [cas comptables et thermiques](../specs/mission.md) avec les modules communs disponibles. Restaurer une partie pendant l’extraction, puis comparer stocks, chaleur, dette et journal à une exécution continue.
5. **Édition puis rendu**. Générer, éditer et réimporter un système. Vérifier que les observations communes sont identiques avec le terminal et le client graphique. Tester aussi des données modifiées sans recompilation.

Pour chaque étape, inscrire la catégorie, le propriétaire de l’état, l’API moteur vérifiée, les alternatives et les effets sur les sauvegardes. Une loi physique flottante annoncera sa tolérance entre plateformes. Quantités comptables, ordre des commandes et identités exigent une égalité exacte.
