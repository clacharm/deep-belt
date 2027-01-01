# Pilotage assisté, équipage et robots

Demandes de Cédric du 01/01/2027. **Rien de ce document n’est livré.** Les chiffres sont des valeurs d’essai, à externaliser dans les contenus.

## Plan de vol en trois phases

Le joueur choisit une destination, puis un plan : accélération, trajet balistique moteur coupé, freinage. L’ordinateur de bord calcule, le joueur arbitre.

| Réglage | Effet |
| --- | --- |
| Accélération | Bornée par la poussée, la masse et la tenue de l’équipage |
| Durée balistique | Plus elle est longue, moins le vol consomme de propergol, plus il dure |
| Marge de propergol | Réserve gardée à l’arrivée. Un plan qui l’entame est refusé |

L’écran compare plusieurs plans : durée, propergol, accélération subie, heure d’arrivée. Les profils économique, commercial, rapide et urgence de la [physique](physique.md) sont des réglages tout faits.

La phase balistique n’a d’intérêt que si le propergol est compté : sans consommation, pousser sans arrêt est toujours plus rapide. Les deux se livrent ensemble. Le propergol est une ressource du vaisseau, et sa masse diminue pendant la poussée.

## Ce que supporte l’équipage

L’accélération et sa durée sont limitées par le corps humain. Les couchettes repoussent cette limite, selon leur qualité.

| Couchette | Accélération tenue longtemps | Pointe brève |
| --- | --- | --- |
| Siège ordinaire | 1 g | 3 g |
| Couchette moulée | 2 g | 6 g |
| Couchette à immersion | 4 g | 10 g |

- La limite du vol est la plus petite de trois : moteur, structure, équipage.
- L’écran dit laquelle limite, pour que le joueur sache quoi améliorer.
- Un équipage couché ne travaille pas : ni réparation, ni analyse pendant la poussée forte.
- Un vaisseau sans équipage, sonde ou robot, n’a pas cette limite.
- Les couchettes sont un équipement du vaisseau, achetable plus tard. Deux vaisseaux identiques peuvent en avoir de différentes.

L’Écope actuelle accélère à 0,017 g à vide : ses couchettes ne la limitent pas. Elles comptent à partir d’un moteur plus puissant, qui est l’autre amélioration à proposer.

## Pilote automatique

| Mode | Comportement | Fin du mode |
| --- | --- | --- |
| Rejoindre | Suit le plan de vol jusqu’à l’arrêt | Arrivée |
| Tenir la position | Reste à une distance choisie, dans une direction fixe | Ordre du joueur, ou réserve de propergol atteinte |
| Orbiter | Tourne autour du lieu à une distance choisie | Ordre du joueur |
| S’éloigner | Gagne une distance de sécurité | Distance atteinte |

Autour d’un petit astéroïde, la gravité est très faible. Pour le Lot 7, avec 600 m de rayon et une densité supposée de 2 500 kg/m³, une orbite à 1 800 m du centre se parcourt à environ 0,3 m/s, en 11 heures. L’orbite ne consomme presque rien, mais elle est lente. Tenir la position ou tourner plus vite demande une poussée continue. La densité devient une propriété du lieu.

Le joueur peut reprendre la main à tout moment. Chaque mode est un ordre de la simulation, identique dans la fenêtre et dans le terminal.

## Sondes et expertise

Avant l’expertise, la composition d’un astéroïde est inconnue. Une sonde donne une estimation par secteur, avec une incertitude.

| Sonde | Ce qu’elle apporte | Limite |
| --- | --- | --- |
| Survol | Forme, rotation, teneurs grossières | Grande incertitude |
| Orbitale | Carte des teneurs en surface | Lente |
| Foreuse | Teneurs en profondeur, à un endroit | Un seul secteur, usure |

Le joueur voit toujours l’estimation et sa marge d’erreur, jamais la valeur exacte. Un relevé garde sa date et peut se vendre.

## Robots miniers

Un robot est envoyé vers un secteur, extrait par lots, puis rapporte son chargement à la soute.

| Caractéristique | Effet |
| --- | --- |
| Débit | Masse extraite par heure |
| Rendement | Part du minerai récupérée, le reste part en rejets |
| Chargement | Masse rapportée par voyage |
| Énergie, autonomie | Nombre de lots avant de rentrer se recharger |
| Roche admise | Glace, silicates ou métal |
| Fiabilité | Risque de panne, entretien |

Les modèles vont du robot d’occasion, lent et fragile, au robot spécialisé. Un robot s’arrête si la soute est pleine, et le joueur en est prévenu.

## Classement et répartition

| Besoin | Classe | Où |
| --- | --- | --- |
| Plan en trois phases, limites d’accélération, modes automatiques | B | Deep Belt, `flight` et `game` |
| Couchettes, sondes, robots, densités | C | `content/`, mêmes contrôles que les vaisseaux |
| Équipement de départ de L’Écope | D | Scénario |
| Cycles d’extraction, énergie, stocks, réservations | A | Simwright, `industry` et `resources` |
| Estimations et incertitudes par agent | A | Demande A6, pas encore dans le moteur |
| Choix du plan, affichage des limites | F | Fenêtre et terminal |

## Ordre proposé

1. **Plan de vol** : propergol, trois phases, couchettes et limite affichée.
2. **Pilote automatique** : tenir la position et orbiter.
3. **Extraction** : un premier robot minier, avec les machines du moteur.
4. **Expertise** : une première sonde et des teneurs incertaines.
5. **Améliorations** : acheter couchettes, moteur, robots et sondes, avec le commerce.

## Essais attendus

- Un plan plus long en phase balistique consomme moins et arrive plus tard.
- Avec le même moteur puissant, une meilleure couchette raccourcit le vol. Avec un moteur faible, elle ne change rien.
- Un plan qui dépasse la tenue de l’équipage est refusé, en nommant la limite.
- Le propergol réservé au retour n’est jamais consommé à l’aller.
- Une orbite tenue pendant un tour complet revient au même point.
- Une soute pleine arrête le robot sans perdre de minerai.
- Un robot ajouté dans un fichier fonctionne sans recompiler.
