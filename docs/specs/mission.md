# Première sortie jouable

Objectif du premier prototype en terminal. Rentrer à Sillage, vendre la cargaison et payer la révision du moteur. Les chiffres ci-dessous servent de scénario de test provisoire.

## Au quai

Le récupérateur L’Écope dispose de 3 000 crédits, d’une dette de 12 000 crédits et d’une soute de 20 t. Le moteur usé exige une révision de 800 crédits. Le premier versement de 500 crédits arrive à 48 h. Seuls le quai et le catalogue de prospection sont visibles.

1. Acheter pour 200 crédits l’orbite d’un astéroïde. La carte révèle sa trajectoire. La composition reste inconnue.
2. Prévoir l’interception et réserver le propergol de retour pour une soute pleine. Afficher durée, marge avant échéance et coût estimé.
3. Rejoindre la cible, égaliser les vitesses, sonder la surface puis choisir un front de taille.
4. Extraire par lots. Comparer à chaque lot la durée du retour et la capacité thermique restante. Autoriser le départ avec une soute partielle.
5. Recalculer le vol chargé, s’amarrer et consulter l’offre actualisée. Vendre, réviser le moteur et régler l’échéance. Afficher le bilan.

## Recette reproductible

Pour isoler la comptabilité, fixer les frais de propulsion aller et retour à 300 crédits au total et le prix du fer à 120 crédits/t. Geler les autres achats du port durant cet essai.

| Cas | Résultat attendu |
| --- | --- |
| 15 t vendues avant 48 h, révision et échéance payées | 3 000 − 200 − 300 + 1 800 − 800 − 500 = 3 000 crédits. Dette restante de 11 500 hors intérêts |
| Capacité libre de 6 t pour 15 t offertes | 720 crédits reçus, 9 t à bord, nouvelle offre de 0 t |
| Retour impossible avec 20 t | Le planificateur indique la masse à décharger avant de valider le départ |
| Radiateur endommagé en extraction | Débit réduit ou arrêt, support de vie prioritaire, reprise après refroidissement |

La première version peut utiliser deux orbites circulaires, un seul minerai et un marché local. La deuxième ajoute le forage voxel testable sans fenêtre. La troisième introduit un concurrent et des messages retardés. Chaque étape doit permettre de rejouer la sortie complète.

Les montants, échéances et conditions initiales ci-dessus sont des valeurs de recette à externaliser dans le scénario. La capacité nominale appartient à la définition du vaisseau. Voir le [contrat des contenus](../architecture/contenus.md).
