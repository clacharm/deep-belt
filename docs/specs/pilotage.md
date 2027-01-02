# Pilotage assisté, équipage et robots

Demandes de Cédric du 01/01/2027. **Livré** : le calcul du vol en trois phases, le propergol, la limite de l’équipage et les objectifs automatiques, dans la simulation et la commande `deep-belt fly`. Moteur, réservoir et couchettes sont des équipements décrits dans des fichiers. Le calculateur de la fenêtre règle le vol et le dessine. Le pilote automatique tient la position, orbite et change de distance. Un premier robot minier remplit la soute. **Pas encore livré** : tout le reste, dont l’objectif « échéance » à part entière et les postes à bord. Les chiffres sont des valeurs d’essai, à externaliser dans les contenus.

## Boucle de jeu

Une sortie complète, du quai au quai :

1. **Sonder l’espace** depuis le vaisseau pour repérer des cibles autour.
2. **Aller au calculateur**, choisir une cible et préparer le vol.
3. **Revenir au poste de pilotage** et suivre le trajet.
4. **Se mettre en orbite** autour de la cible, ou tenir la position.
5. **Envoyer une sonde**, lire son relevé et choisir un secteur.
6. **Envoyer un robot minier** et remplir la soute.
7. **Rentrer et vendre**, puis améliorer le vaisseau.

## Se déplacer dans le vaisseau

Le joueur se déplace à la première personne entre les postes. Chaque poste ouvre son écran.

| Poste | Usage |
| --- | --- |
| Pilotage | Vue du trajet, commandes de vol, pilote automatique |
| Calculateur | Ordinateur de navigation |
| Détection | Balayage de l’espace, liste des cibles trouvées |
| Baie des robots | Choix, lancement et suivi des sondes et des robots miniers |
| Soute | Chargement, masse et place restante |
| Couchettes | Obligatoires pendant une forte accélération |

- Une première version passe d’un poste à l’autre avec une touche. La marche dans les couloirs vient ensuite, sans changer les règles.
- Pendant une forte accélération, l’équipage reste couché : le joueur garde les écrans de sa couchette, sans pouvoir marcher.
- Sous poussée, le plancher est du côté du moteur. En balistique, on flotte.
- Le temps continue pendant les déplacements, sauf en pause. Les déplacements sont de l’affichage : ils ne changent pas la simulation.

## Plan de vol en trois phases

Le joueur choisit une destination, puis un plan : accélération, trajet balistique moteur coupé, freinage. L’ordinateur de bord calcule, le joueur arbitre.

| Réglage | Effet |
| --- | --- |
| Accélération | Bornée par la poussée, la masse et la tenue de l’équipage |
| Durée balistique | Plus elle est longue, moins le vol consomme de propergol, plus il dure |
| Marge de propergol | Réserve gardée à l’arrivée. Un plan qui l’entame est refusé |

L’écran compare plusieurs plans : durée, propergol, accélération subie, heure d’arrivée. Les profils économique, commercial, rapide et urgence de la [physique](physique.md) sont des réglages tout faits.

La phase balistique n’a d’intérêt que si le propergol est compté : sans consommation, pousser sans arrêt est toujours plus rapide. Les deux se livrent ensemble. Le propergol est une ressource du vaisseau, et sa masse diminue pendant la poussée.

## Ordinateur de navigation

Un écran de la fenêtre, avec l’aspect d’un ordinateur de bord, sert à préparer le vol. Le temps est arrêté pendant qu’on l’utilise.

**Vue du système.** Les orbites, les lieux et l’étoile, vus de dessus, avec zoom. Le joueur y choisit sa destination.

**Vue du transfert.** Un cadrage serré entre les deux orbites, celle du départ et celle de la cible. Elle montre :

- la cible aujourd’hui, son déplacement pendant le vol et sa position à l’arrivée ;
- la trajectoire, avec une couleur par phase : accélération, balistique, freinage ;
- le vaisseau et la cible à une même date, que le joueur déplace le long du vol.

**Carte et liste des lieux.** Demande de Cédric du 02/01/2027, livrée. Les orbites sont dessinées dans toutes les vues. À droite, les lieux sont classés par distance ou par durée du vol le plus rapide. Ceux que le propergol ne permet pas d’atteindre sont à la fin. La carte se centre sur le trajet, le vaisseau ou le lieu choisi.

**Fiche d’un lieu.** Demande de Cédric du 02/01/2027. Première version livrée : taille, masse, gravité au sol et part en % de chaque matériau à extraire, d’après le catalogue. À faire : des valeurs qui dépendent de ce que le joueur sait, voir [les sondes](#sondes-et-expertise).

**Simuler, charger, partir.** Demande de Cédric du 02/01/2027, livrée.

1. **Simuler** : le vol défile sur la carte, avec la vitesse et le propergol à chaque moment. Rien n’est engagé.
2. **Charger** : le trajet va dans l’ordinateur de bord. Il est recalculé jusqu’au départ, car les lieux bougent.
3. **Partir** : au poste de pilotage, tenir la touche 1,5 s. La relâcher annule.

En vol, changer de cap reste possible : charger un autre trajet, puis tenir la touche 4 s. Le propergol déjà brûlé est perdu.

**Réglages.** Le joueur fixe l’accélération maximale de départ, celle du freinage et la durée balistique. Il peut aussi fixer la durée du vol : l’ordinateur en déduit la poussée. Chaque réglage recalcule aussitôt le point de rencontre, car une cible mobile n’est plus au même endroit si le vol dure plus longtemps.

**Mode automatique.** Le joueur choisit un objectif, et l’ordinateur règle la poussée et la durée balistique à sa place. Il peut ensuite les modifier à la main.

| Objectif | Ce que l’ordinateur cherche |
| --- | --- |
| Temps | Le vol le plus court que permettent moteur, équipage et propergol |
| Propergol | Le vol le moins gourmand, avec une durée maximale choisie |
| Coût | La plus petite somme du propergol et du coût de chaque heure : équipage, usure, loyer |
| Échéance | Le moins de propergol pour arriver avant une date, par exemple celle d’un contrat |
| Confort | La plus faible accélération pour une durée maximale choisie |

Sans durée maximale, l’objectif « propergol » donnerait un vol sans fin. Le coût attend les prix du propergol et de l’heure de vol : des valeurs d’essai dans les contenus suffisent avant le commerce.

Tous les objectifs respectent la réserve de propergol et la limite d’accélération. L’ordinateur montre le plan retenu à côté du plan le plus rapide, pour comparer.

**Résultats.** Durée totale et durée de chaque phase, vitesse maximale, propergol consommé et restant, accélération subie et limite atteinte. Un plan impossible reste affiché, avec sa raison, et ne peut pas être lancé.

La simulation calcule le plan et les points de la trajectoire. L’écran les dessine, sans règle de calcul.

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

**Choix de la première version :**

- À l’arrivée, le vaisseau tient la position. Il brûle environ 5 kg par jour au Lot 7. Amarré à une station, il ne brûle rien.
- Le dernier kilogramme de propergol sert à se mettre en orbite : un réservoir vide ne fait pas tomber le vaisseau.
- L’orbite est circulaire, à la distance actuelle. La poussée pour y entrer dure quelques secondes et compte comme immédiate.
- Changer de distance garde la même direction. La plus petite distance est celle d’arrêt, la plus grande un tiers du rayon de Hill, où l’étoile commence à perturber l’orbite.
- « S’éloigner » est un changement de distance. La direction et une réserve de propergol ne se choisissent pas encore.

### Approche choisie à l’ordinateur de bord

Demande de Cédric du 02/01/2027, à faire. Le joueur choisit le mode et la **hauteur au-dessus du sol** : par exemple vol stationnaire à 10 m, ou orbite à 100 m.

- La hauteur se compte entre le sol et le point le plus bas du vaisseau, et non depuis le centre du lieu. L’Écope mesure 40 m de long : à 10 m, son orientation compte.
- Le relief doit donc appartenir à la simulation. Aujourd’hui, seule la fenêtre le dessine.
- **Détection d’obstacle** : l’ordinateur compare la trajectoire avec le relief et les corps proches avant de partir. Il refuse, ou propose la hauteur sûre la plus basse. En route, un obstacle nouveau déclenche une alerte, puis un arrêt ou un évitement.
- Une orbite basse doit passer au-dessus du plus haut relief. Le stationnaire ne regarde que le sol sous le vaisseau.
- L’ordinateur affiche la consommation : près d’un corps lourd, le stationnaire coûte cher.
- La qualité du capteur limite la distance de détection. Il s’améliore comme les autres équipements.

Le joueur peut reprendre la main à tout moment. Chaque mode est un ordre de la simulation, identique dans la fenêtre et dans le terminal.

## Sonder l’espace

Au début, le joueur connaît les stations et quelques astéroïdes. Les autres corps existent, mais restent à découvrir.

| Moyen | Ce qu’il trouve | Limite |
| --- | --- | --- |
| Télescope | Direction et éclat d’un corps, puis son orbite après plusieurs mesures | Lent, un secteur du ciel à la fois |
| Radar | Distance, vitesse et taille | Portée courte, demande beaucoup d’énergie |
| Spectromètre | Type de roche probable : glace, silicates, carbone ou métal | Ne voit que la surface |

- Une détection donne une orbite incertaine. D’autres mesures la précisent, et un vol n’est possible que si elle est assez sûre.
- Un grand corps sombre se voit moins bien qu’un petit corps clair : l’éclat seul ne donne pas la taille.
- Un meilleur instrument porte plus loin et mesure plus vite. C’est une amélioration du vaisseau.
- Une découverte peut se vendre, ou rester secrète.

## Sondes et expertise

Demande de Cédric du 02/01/2027, à faire : la fiche d’un astéroïde, d’une planète ou d’une lune évolue avec ce que l’on en sait.

| Source | Ce que montre la fiche |
| --- | --- |
| Rien | Position approchée, le reste inconnu |
| Catalogue | Taille et composition probables, avec une large fourchette, par exemple « fer 40 à 80 % » |
| Télescope, spectromètre | Composition de la surface, fourchette plus étroite |
| Passage ou orbite | Masse et gravité mesurées |
| Sonde posée, forage | Composition précise, secteur par secteur |

- La fiche indique la source et la date de chaque valeur.
- La vraie composition existe dès le départ dans la simulation. L’écran ne montre jamais plus que ce que le joueur sait.
- Une fourchette peut se tromper : partir sur une simple estimation est un pari.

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

**Choix de la première version :**

- Le vaisseau part avec un robot, et sa baie en porte trois. Les modèles sont décrits dans `content/robots/`. Chaque lieu donne la liste de ce qu’il contient, connue d’avance : l’expertise viendra avec les sondes.
- Le robot rapporte un chargement entier par trajet. Le minerai entre en soute à la fin du trajet.
- La batterie contient de l’énergie, et chaque trajet en prend autant. Le robot vide sa batterie, se recharge à bord, puis repart seul.
- La panne arrive à un nombre de trajets connu, chargement livré. L’entretien, fait avant, est plus court que la réparation. Il se demande pour une date : le robot finit d’abord son trajet, et reprend sa mission ensuite.
- Entretien et réparation usent des pièces de rechange, prises dans la réserve du robot. Elle se remplit à quai.
- Le vaisseau ne part pas sans ses robots. Un trajet commencé se termine toujours.
- Batterie, usure et entretien sont tenus par le moteur Simwright : un robot est une de ses machines. La recharge ne consomme encore rien du vaisseau.

## Flotte, dépôts et raffinage

Demandes de Cédric du 02/01/2027. **Livré** : plusieurs robots miniers, achetés au quai, qui travaillent en même temps et reçoivent des ordres séparés. Le reste est à faire.

- **Plusieurs robots** : ils extraient en même temps et remplissent la soute plus vite. Des **drones de chargement** portent le minerai pendant que les robots miniers restent au front de taille.
- **Travail sans le vaisseau** : les robots restent sur un astéroïde et remplissent un dépôt sur place. Le joueur fait le tour de ses astéroïdes, et les drones chargent la soute à chaque passage.
- **Alertes** : chaque site envoie régulièrement son état : minerai en dépôt, batterie, usure, panne, dépôt plein, intrusion. Une alerte porte la date de son envoi.
- **Vol** : un site laissé seul peut perdre son minerai ou ses robots. Des **robots gardes** réduisent ce risque.
- **Robots raffineurs** : ils transforment le minerai brut en matière raffinée, plus chère à la tonne. La soute rapporte plus à chaque voyage.

Règles proposées, à confirmer :

- Un dépôt a une capacité. Plein, il arrête les robots du site sans perdre de minerai.
- Un site a besoin d’énergie et de pièces de rechange sur place, donc d’une visite de temps en temps.
- Le raffinage prend du temps et de l’énergie et laisse des rejets : la masse sortie, rejets compris, égale la masse entrée.
- Le risque de vol dépend de la valeur laissée, de la durée et des gardes. Il est tiré d’une graine : rejouée, une partie donne les mêmes vols. Le joueur voit le niveau de risque avant de partir.
- Robots, drones, gardes et raffineurs s’achètent à quai et sont décrits dans `content/`.

## Garage et soutes modulables

Demande de Cédric du 02/01/2027, à faire.

**Garage.** Une vue intérieure montre les robots dans leurs baies, avec leur état : batterie, usure, pièces, panne. Le joueur y choisit un robot, l’entretient ou l’envoie. Les baies vides se voient aussi.

**Soutes.** Le vaisseau a plusieurs soutes dès le début, chacune avec son type et sa capacité. La soute unique actuelle disparaît.

| Type | Pour | Particularité |
| --- | --- | --- |
| Vrac | Minerai brut | Robuste et léger |
| Froide | Glace | Consomme de l’énergie ; sans froid, la glace se perd peu à peu |
| Conteneurs | Marchandises, pièces, matière raffinée | Protège une cargaison chère |
| Citerne | Propergol, liquides et gaz | Étanche, sous pression |

- Une matière n’entre que dans un type de soute qui l’accepte. Chaque matériau déclare les types admis, dans les contenus.
- Un module de soute s’achète, se vend et s’échange à quai. Il a une masse, un prix et une place.
- Choisir ses soutes, c’est choisir son voyage : tout en vrac pour le fer, ou un mélange pour saisir une occasion.
- L’écran montre le remplissage de chaque soute, et la vue extérieure montre les vrais modules.

## Salle des marchés

Demande de Cédric du 02/01/2027, à faire. À quai, le joueur ouvre une salle des marchés et y vend son minerai, ou tout ce qui se vend.

**Cours local**

- Un tableau montre chaque matériau : prix d’achat, prix de vente, stock du quai, place libre, quantité en soute et tendance.
- Le joueur choisit un matériau et une quantité, voit le total, puis confirme. Aujourd’hui, `T` vend tout d’un coup au prix fixe.
- Le cours dépend du stock du quai : il monte quand le matériau manque et baisse quand le quai se remplit. La consommation de la station et les arrivages au hasard le font donc bouger.
- Une grosse vente fait baisser le cours pendant la vente. Le total affiché en tient compte.
- La station achète un peu moins cher qu’elle ne vend : acheter et revendre sur place ne rapporte rien.
- Une courbe montre l’évolution du cours.

**Cours des autres stations**

- Un cours voyage à la vitesse de la lumière. L’écran montre le dernier cours **reçu** et son âge, par exemple « Callisto, il y a 42 min ».
- Entre Sillage et ses voisins, à 100 000 km, le retard est d’un tiers de seconde : il ne se remarque pas. Entre Sillage et Jupiter, il va d’environ 20 à 65 minutes selon la position des deux.
- Le vrai risque vient surtout du voyage : le cours peut changer avant l’arrivée, et un concurrent peut remplir le quai. C’est [l’offre périmée](monde.md).
- L’écran ne donne jamais le cours actuel d’une station lointaine. Il indique toujours l’âge de l’information.

La règle du prix appartient à la simulation, identique dans la fenêtre et dans le terminal. Elle remplacera le prix fixe de [la mission](mission.md), dont l’équilibre sera à revoir.

## Banque

Demande de Cédric du 02/01/2027, à faire. À quai, le joueur ouvre le guichet de la banque et y emprunte de l’argent.

- **Emprunter** : choisir une somme et une durée. L’écran montre le taux, chaque échéance et le total à rendre, avant de confirmer.
- **Rembourser** : aux dates prévues, ou en avance pour payer moins d’intérêts.
- **Plafond et taux** : ils dépendent de ce que possède le joueur (vaisseau, robots, cargaison), de ses dettes et de ses paiements passés. Un bon payeur emprunte plus, et moins cher.
- **Garantie** : un prêt s’appuie sur un bien, par exemple un robot ou le vaisseau.
- **Retard** : d’abord une pénalité et un taux plus élevé, puis la saisie de la garantie. Un premier retard ne fait pas perdre la partie.
- La dette de départ, 12 000 crédits, devient un prêt comme les autres. Un retard sur ce prêt fait aujourd’hui perdre la mission : la règle est à revoir.
- **Le but de la mission compte l’argent emprunté en moins.** Sinon, il suffirait d’un prêt pour gagner.
- Les intérêts se calculent en crédits entiers, à des dates fixes : le même choix donne le même résultat à toute vitesse du temps.

Un prêt sert à acheter plus tôt un robot ou une soute. Il doit pouvoir rapporter plus qu’il ne coûte, sans être toujours le bon choix.

## Création de valeur et monnaie

Demande de Cédric du 02/01/2027, à faire. Extraire une matière et la vendre crée de la valeur : il reste moins de matière dans l’astéroïde, et la quantité d’argent en circulation peut monter.

**La matière se conserve.** Ce qui sort d’un gisement se retrouve dans une soute, un stock, un produit ou une consommation. Un gisement vidé le reste.

**La monnaie n’est pas fixe.** Aujourd’hui, le quai paie sans limite, sans que l’on sache d’où vient l’argent. À la place, chaque station a une caisse, et l’argent n’apparaît ou ne disparaît que par des règles connues :

| Événement | Quantité d’argent |
| --- | --- |
| Achat, vente, salaire, loyer | Inchangée : elle change de main |
| Matière nouvelle livrée à une station | Monte d’une part de sa valeur, versée à la caisse de la station |
| Prêt accordé par la banque | Monte |
| Prêt remboursé | Baisse |

- Transformer ajoute aussi de la valeur : une tonne raffinée vaut plus que le minerai qu’elle a demandé.
- La caisse d’une station limite ses achats. Une petite station ne peut pas tout acheter, même avec de la place.
- Si l’argent augmente plus vite que les biens, les prix montent. Si une matière arrive en masse, son cours baisse. Inonder le marché rapporte donc de moins en moins.
- Un écran de la banque montre la matière extraite, l’argent en circulation et l’évolution des prix.
- **Contrôle** : à toute date, l’argent total égale l’argent du départ, plus celui qui a été créé, moins celui qui a été détruit. Un test le vérifie, comme pour la matière.

La part créée à la livraison est un réglage du scénario. Zéro donne une économie où l’argent ne fait que circuler, hors prêts.

**Mise en œuvre proposée**, du plus simple au plus complet :

1. **Registre.** `src/ledger.rs` tient les comptes du joueur, de chaque station et de la banque. L’argent n’y bouge que par trois opérations : virer, créer, détruire. `Account` s’appuie dessus.
2. **Caisse des stations.** Une vente est un virement de la station au joueur, borné par sa caisse.
3. **Création à la livraison.** Le jeu compte, pour chaque matériau, la masse extraite qui n’a pas encore créé d’argent. Une livraison crée de l’argent pour cette masse seulement, une seule fois : racheter puis revendre la même tonne ne crée rien.
4. **Cours.** Le prix dépend du stock, puis de la quantité d’argent en circulation.
5. **Prêts.** Créer à l’accord, détruire au remboursement.

Aujourd’hui, l’argent est un simple nombre de `src/trade.rs`, hors du journal du moteur. Le registre garde donc son propre historique, daté, pour qu’un rejeu le retrouve.

## Système solaire, champs d’astéroïdes et lunes

Demandes de Cédric du 02/01/2027, à faire.

- **Planètes à leur vraie place** : orbites réelles, à partir d’éléments orbitaux publiés, et position calculée pour la date de départ du scénario. Cette date reste à choisir.
- **Ceinture principale** à sa vraie place, entre Mars et Jupiter. Sillage et ses voisins, à 404 millions de km du Soleil (2,7 ua), y sont déjà.
- **Champs d’astéroïdes** : des groupes locaux de rochers proches. C’est un choix de jeu : la vraie ceinture est presque vide, avec des distances énormes entre deux corps. Un champ se crée à partir d’une graine, et ses rochers sont des obstacles à détecter.
- **Autres stations**, avec leurs prix et leurs stocks.
- **Cérès, Callisto, Phœbé** et d’autres lunes.

Ce que cela demande :

- **Des lunes qui tournent autour d’une planète.** Aujourd’hui, tous les corps tournent autour du Soleil. Cérès, planète naine de la ceinture, n’en a pas besoin : elle peut venir en premier. Callisto tourne autour de Jupiter, et Phœbé autour de Saturne.
- **De meilleurs moteurs.** Avec L’Écope d’origine, qui atteint environ 3,3 km/s, Jupiter est au mieux à plus de trois ans de vol.
- **Plus de poussée pour les gros corps.** La gravité au sol de Cérès vaut environ 0,029 g, et L’Écope pousse à 0,013 g : elle peut orbiter autour de Cérès, pas y rester en stationnaire près du sol.
- Un affichage qui reste lisible de 10 m à un milliard de kilomètres.

## Améliorations

Chaque lieu et chaque appareil du vaisseau est un équipement remplaçable. Un équipement est décrit dans un fichier de contenu : en ajouter un ne demande pas de recompiler.

| Équipement | Ce qu’un meilleur modèle change |
| --- | --- |
| Moteur | Poussée, et vitesse d’éjection : moins de propergol pour le même vol |
| Réservoir | Propergol emporté, mais masse à vide plus grande |
| Couchettes | Accélération supportée, et pendant combien de temps |
| Soute | Masse transportée |
| Calculateur | Objectifs automatiques disponibles, nombre de plans comparés, précision des prévisions |
| Ordinateur de bord | Modes du pilote automatique, robots suivis en même temps |
| Baie des robots | Nombre et taille des robots et des sondes, recharge |
| Robots miniers et sondes | Voir leurs tableaux |
| Télescope | Portée, et durée d’un balayage |
| Radiotélescope et radar | Distance et taille des corps sombres, écoute des balises |
| Spectromètre | Finesse du type de roche |

- Chaque équipement a une masse, un prix et une place. Un vaisseau a un nombre limité de places de chaque sorte.
- Remplacer une pièce se fait à quai. La pièce retirée se revend, ou va en soute.
- Un gain a toujours un prix : masse, énergie, encombrement ou entretien.
- Le calculateur d’origine sait déjà faire un plan à la main et le plan le plus rapide, pour ne bloquer personne.

## Classement et répartition

| Besoin | Classe | Où |
| --- | --- | --- |
| Plan en trois phases, limites d’accélération, modes automatiques | B | Deep Belt, `flight` et `game` |
| Équipements, sondes, robots, densités | C | `content/`, mêmes contrôles que les vaisseaux |
| Équipement de départ de L’Écope | D | Scénario |
| Cycles d’extraction, énergie, stocks, réservations | A | Simwright, `industry` et `resources` |
| Corps à découvrir, portée et précision des instruments | B, C | Deep Belt et `content/` |
| Postes et déplacements à bord | F | `client/` |
| Estimations et incertitudes par agent | A | Demande A6, pas encore dans le moteur |
| Choix du plan, affichage des limites | F | Fenêtre et terminal |

## Ordre proposé

1. **Plan de vol** : propergol, trois phases, couchettes et limite affichée.
2. **Calculateur** : ordinateur de navigation, mode automatique, passage entre les postes avec une touche.
3. **Pilote automatique** : tenir la position et orbiter.
4. **Extraction** : un premier robot minier, avec les machines du moteur.
5. **Vente** : vendre la cargaison au retour. La boucle est alors jouable du début à la fin.
6. **Flotte** : acheter d’autres robots. Livré.
7. **Arrivages** : des lots tirés au hasard au quai. Livré.
8. **Approche** : hauteur choisie, relief et détection d’obstacle.
9. **Garage et soutes** : robots visibles dans leurs baies, plusieurs soutes selon la matière.
10. **Salle des marchés** : cours local selon le stock, vente et achat au choix.
11. **Banque et monnaie** : prêts, intérêts et garantie ; caisse des stations et argent créé par la matière livrée.
12. **Système solaire** : planètes à leur vraie place, Cérès, autres stations avec leurs cours reçus en retard, puis lunes et champs d’astéroïdes.
13. **Raffinage** : un robot raffineur et la vente de matière raffinée.
14. **Sites autonomes** : dépôt et drones de chargement, robots laissés au travail, alertes et tournée.
15. **Expertise** : une première sonde et des teneurs incertaines.
16. **Détection** : des corps à découvrir autour du vaisseau.
17. **Vol et gardes** : des sites à protéger.
18. **Améliorations** : couchettes, moteur, instruments et autres équipements.
19. **Intérieur du vaisseau** : marcher d’un poste à l’autre.

## Essais attendus

- Le point de rencontre calculé est la position de la cible à la date d’arrivée, pour toute durée balistique.
- Aucun plan du joueur ne fait mieux que le mode automatique sur l’objectif choisi, parmi une grille de réglages.
- Un plan plus long en phase balistique consomme moins et arrive plus tard.
- Avec le même moteur puissant, une meilleure couchette raccourcit le vol. Avec un moteur faible, elle ne change rien.
- Un plan qui dépasse la tenue de l’équipage est refusé, en nommant la limite.
- Le propergol réservé au retour n’est jamais consommé à l’aller.
- Une orbite tenue pendant un tour complet revient au même point.
- Une soute pleine arrête le robot sans perdre de minerai.
- Un robot ajouté dans un fichier fonctionne sans recompiler.
- Deux robots remplissent la soute plus vite qu’un seul, sans jamais la dépasser.
- Raffiner ne crée ni ne perd de masse.
- Un site laissé seul donne le même résultat, que le joueur avance le temps d’un coup ou par petits pas.
