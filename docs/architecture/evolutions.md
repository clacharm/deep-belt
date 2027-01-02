# Demandes d’évolution à discuter avec Simwright

Ces demandes sont ouvertes dans Deep Belt. Les signatures ci-dessous décrivent des contrats souhaités en pseudo-code. Les noms publics définitifs seront vérifiés dans le dépôt moteur. Regrouper les travaux avec les étapes de la [feuille de route commune](https://github.com/clacharm/simwright/blob/main/docs/specifications.md) avant de créer une bibliothèque.

## A1 · Catalogue partagé et unités

**Besoin.** Charger les matériaux et recettes une fois pour le jeu, les scénarios, l’usine et leurs éditeurs. Les deux jeux utilisent quantités, puissance, temps et références. Le [contrat des contenus](contenus.md) propose les règles.

**Interface proposée.** Décrire les types enregistrés, lire des documents versionnés, résoudre un ensemble de paquets en catalogue immuable ou diagnostics, écrire les modifications ciblées. Les applications enregistrent leurs schémas spécifiques. Le moteur reçoit des définitions résolues sans dépendance au système de fichiers.

**Impact et recette.** Partager les conversions avec les recettes de jouets. Conserver les identifiants propres à chaque jeu dans ses paquets. Charger les mêmes définitions en ordre inverse et comparer les références. Une recette inconnue doit échouer avant la création du monde.

**État au 01/01/2027**, révision `59f9d026`. `content::Catalog` charge ressources et recettes, `content::reader::is_key` vérifie les identifiants et `Diagnostic::translate` traduit les erreurs. Deep Belt garde son propre lecteur, `src/reader.rs`, pour les listes de tables et les vecteurs. `docs/API.md` du moteur ne décrit pas encore `content::reader` : impossible de savoir, sans lire son code, si ce module les couvre.

## A2 · Commandes et échéances ponctuelles

**Besoin.** Une arrivée peut être déplacée après une panne. Une livraison à l’usine peut subir le même retard. La façade actuelle pilote des systèmes périodiques et leur activation. Un vol exige une échéance unique et révisable, y compris à une date hors période.

**Interface proposée.** Soumettre une commande datée et obtenir sa séquence. Programmer une échéance identifiée par propriétaire et génération, remplacer ou annuler une génération, lire les faits après clôture. Valider la nouvelle date et la capacité de l’agenda avant d’invalider l’ancienne. Rejeter date clôturée, dépassement et génération périmée. Préserver les phases et l’ordre du noyau.

**Impact et recette.** Conserver la sémantique des machines périodiques. Replanifier une arrivée de 10 à 12 s, sauvegarder à 9 s, reprendre et constater une seule arrivée à 12 s. Une commande reçue après la clôture à 12 s ne réécrit pas le passé.

**État au 01/01/2027**, révision `59f9d026`. `Engine::schedule` et `Engine::cancel` couvrent le besoin du vol : `tests/flight.rs` change de cap en route et constate une seule arrivée. La reprise après sauvegarde reste à essayer.

## A3 · Engagement de ressources et de capacité

**Besoin.** Prévenir la double réservation de propergol ou de place en soute. Une machine de l’usine doit aussi réserver entrées et capacité de sortie. Réutiliser les futurs domaines ressources, industrie et logistique.

**Interface proposée.** Demander une réservation par opération, entrées, sorties, capacité et échéance. Obtenir un engagement ou un refus typé. Terminer ou libérer une seule fois. Prévoir un point de validation commun pour appliquer le changement de volume spatial et les transferts de masse au même instant. Avant écriture, contrôler les versions du front de taille, les quantités, l’énergie et les destinations des rejets.

**Impact et recette.** Pour deux foreuses visant le même bloc, une seule acquiert la matière. Une soute saturée laisse la roche intacte. Une reprise après engagement ne débite rien deux fois. Appliquer le même contrôle à une machine recevant les dernières pièces de bois.

**État au 01/01/2027**, révision `59f9d026`. Besoin couvert pour la soute : `Stores::limit_space` partage la place entre les matériaux, et `Command::Transfer` charge à une date précise. Essai de réception : `tests/cargo.rs`.

## A4 · Puissance, thermique et maintenance

**Besoin.** Le forage et le recyclage peuvent disposer du courant nécessaire tout en dépassant la capacité de refroidissement. Dans l’usine, une panne de refroidissement peut limiter un four. Le sous-marin dissipe dans l’eau.

**Interface proposée.** Soumettre les besoins par intervalle, production, pertes, capacité thermique, priorités et limites. Retourner les allocations, les flux réels et la date du premier seuil. Couper l’intervalle à cette date, réévaluer les charges et enregistrer les restes d’arrondi. Le milieu fournit la loi d’échange. Les machines signalent usure, panne et fin de réparation.

**Impact et recette.** Un refroidissement radiatif spatial et un échange avec l’eau doivent utiliser le même bilan énergétique. Tester la perte d’une aile au milieu d’un cycle. La puissance économisée après arrêt ne doit jamais être débitée rétroactivement.

**État au 02/01/2027**, révision `f3ec5ad8`. Batteries, usure, entretien et changement de recette couvrent le besoin du robot minier : `tests/robot.rs`. Restent ouverts la chaleur et le partage de la puissance du réacteur entre machines et recharges.

**Livré par le moteur le 02/01/2027**, révision `27086a72`, pas encore adopté ici. Un circuit thermique reçoit la chaleur des cycles et l’évacue par paliers. Chaque machine a sa propre limite. La perte d’une aile se commande à une date. Le partage de la puissance du réacteur entre machines et recharges est livré aussi, révision `99726ef5` : chacun se sert selon son rang. L’ordre voulu dans le jeu reste à choisir avec Cédric.

## A5 · Commerce, entreprises et transport

**Besoin.** Le dernier acheteur ne possède que six tonnes de capacité. Le règlement doit respecter les finances du quai, la propriété et le contrat du transporteur.

**Interface proposée.** Lire une offre datée, soumettre une quantité et un prix limite, puis recevoir quantité acceptée, écritures équilibrées et motif du reliquat. Vérifier les droits et la solvabilité à exécution. La logistique garde un seul propriétaire de la cargaison en transit. Le jeu transmet les prévisions de trajet.

**Impact et recette.** L’usine pourra acheter ses intrants avec la même transaction. Deux vendeurs offrent chacun 15 t à 120 crédits/t pour 6 t libres. Le total payé vaut 720 crédits si les fonds suffisent. Aucun second paiement après rejeu.

**État au 02/01/2027**, révision `5a075369`. Le moteur livre des lots au hasard (`Engine::add_source`) et crée des machines en cours de partie (`Recorder::add_machine`). Essais de réception : `tests/arrivals.rs`. Une source ne livre que des matériaux : Deep Belt tire lui-même les robots à vendre, avec `Random`. Offres datées, prix limite et transporteurs restent ouverts.

## A6 · Agents, connaissances et règles

**Besoin.** Un capitaine agit sur un cours périmé. Un contremaître peut de même recevoir tardivement un signal de panne. Mutualiser agents, métiers, quarts, compétences, besoins, organisations, relations, observations et mémoire.

**Interface proposée.** Enregistrer une observation avec source, émission, réception et destinataire. Lire les connaissances et estimations à date. Évaluer une règle déclarative sur la projection autorisée puis soumettre les commandes produites au moteur. Définir les droits d’accès et séparer les tirages par agent et règle.

**Impact et recette.** L’usine peut livrer immédiatement ses observations locales. Le délai spatial reste calculé par Deep Belt. Rejouer [l’offre périmée](../specs/monde.md) et vérifier que personne ne connaît la saturation avant réception du message correspondant, sauf observation directe.

## A7 · Instantanés, journal et rejeu

**Besoin.** Restaurer au milieu d’une manœuvre ou d’une fabrication, y compris les extensions. Le moteur prévoit déjà une image publique versionnée et une bibliothèque de persistance.

**Interface proposée.** À date close, capturer et valider ensemble état commun et sections d’extensions versionnées. Restaurer dans une partie temporaire, publier après validation complète. Journaliser dates, séquences, commandes, rejets et faits. Le rejeu réinjecte les commandes externes et compare les faits produits. Identifier les versions des générateurs et les états des flux aléatoires.

**Impact et recette.** Une partie de l’usine peut omettre toutes les sections spatiales. Un module nécessaire absent provoque un diagnostic avant reprise. Comparer à l’arrivée une exécution continue, une reprise pendant la poussée et un rejeu du même journal.

**État au 01/01/2027**, révision `59f9d026`. Le moteur sauvegarde, enregistre et rejoue une partie. Deep Belt enregistre ses demandes avec `replay::Recorder`, et `tests/flight.rs` rejoue un chargement, un refus et un changement de cap. Il reste au jeu à sauvegarder le plan de vol, que le moteur ne connaît pas.

## Étude commune avec la simulation sous-marine

Proposer un module indépendant si les deux jeux partagent la même sémantique. Les lois suivantes doivent être testables avec deux conditions aux limites.

| Élément partagé envisagé | Milieu spatial | Milieu sous-marin |
| --- | --- | --- |
| Compartiments, sas, volumes et conduits | Cabine reliée à un sas | Compartiment relié à un ballast |
| Fluides, atmosphères et pression différentielle | Fuite de gaz vers le vide | Entrée d’eau sous pression et compression du gaz |
| Étanchéité et intégrité structurelle | Rupture vers l’extérieur | Rupture sous charge extérieure |
| Support de vie et équipage | Air respirable, exposition au vide | Air respirable, compartiment inondé |
| Autonomie et avaries | Batteries, radiateurs et isolement | Batteries, pompes et isolement |

Contrat à étudier. Fournir graphe de compartiments, substances, état des joints, pressions extérieures et intervalle. Obtenir transferts conservatifs, charges et alertes de franchissement. Vérifier masse totale en circuit fermé, flux nul à pression égale, inversion du sens à pression inversée et isolement après fermeture. Les stocks, l’énergie et le personnel réutilisent A3 à A6. Les lois de rayonnement et d’hydrodynamique restent spécialisées.

## Suivi

Avant de développer, rechercher l’équivalent dans le moteur, consigner le symbole et la révision examinés, puis convenir du contrat avec les jeux concernés. Documenter les incompatibilités, la migration et l’essai de réception. Un double éventuel vit uniquement dans les tests, porte la mention provisoire et disparaît dès que l’essai passe sur la bibliothèque commune.
