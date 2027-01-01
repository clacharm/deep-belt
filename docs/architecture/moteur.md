# Intégration du moteur Rust maison

Le moteur évolue dans un dépôt distinct. Son chemin, le nom de sa bibliothèque Rust et la première révision utilisable restent à préciser. Le calcul de vol et les tests doivent fonctionner sur un poste où seul Deep Belt est présent.

## Responsabilités prévues

| Emplacement | Rôle |
| --- | --- |
| src/lib.rs et src/navigation.rs | Simulation, temps physique, positions et vitesses en double précision |
| src/main.rs et tests/ | Commandes en terminal et scénarios reproductibles |
| src/simulation/ | À créer avec la première mission pour gérer l’horloge, les stocks, les modules et les connaissances |
| clients/graphique/ | Futur paquet Cargo qui relie la simulation au moteur externe |
| Dépôt du moteur | Fenêtre, entrées, caméra, rendu 3D et mise à jour des maillages |

## Premier contrat à tester

Le client transforme un clic de forage en commande avec identifiant de cible, coordonnées locales et date. La simulation vérifie la portée, la capacité de soute et la chaleur, puis renvoie les volumes modifiés et la masse extraite. Le client reconstruit uniquement les portions de maillage concernées. L’emplacement de la génération voxel reste à décider selon les capacités du moteur.

Utiliser une origine locale autour de la caméra avant conversion éventuelle en simple précision. L’horloge de simulation avance indépendamment du nombre d’images affichées. Le client reçoit uniquement les observations accessibles au joueur.

Pour le premier raccordement, créer le client avec son propre manifeste Cargo et y déclarer le moteur par chemin relatif entre dossiers frères. Valider le même journal de commandes en terminal et en 3D à deux fréquences d’affichage. La masse, les crédits, l’heure et les galeries doivent coïncider.
