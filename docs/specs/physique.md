# Vol et ingénierie

## Référence calculable

En unités SI, avec distance D, poussée F et masse totale m, a = F/m. Pour deux demi-trajets symétriques au repos relatif, sans gravité et à masse constante, T = 2√(D/a) et Vmax = √(aD). Le terminal convertit les kilomètres en mètres et prend 1 g = 9,80665 m/s². À poussée fixe, quadrupler la masse double la durée de référence.

## Interception prévue

Conserver la date et les vecteurs de position et de vitesse des corps. Pour chaque durée candidate, propager la destination jusqu’à l’arrivée. Calculer une accélération de départ, une éventuelle dérive et un freinage pour rejoindre sa position et sa vitesse. Rejeter le plan si les réserves, la poussée ou les tolérances d’amarrage sont dépassées. Réévaluer la masse après consommation, extraction ou largage.

Le profil économique limite la consommation, le commercial arbitre coût et durée, le rapide favorise la poussée, l’urgence engage l’usure supplémentaire. Le mode balistique privilégie la dérive. Le mode personnalisé expose les phases. Tester une cible mobile dont la position initiale est vide à l’arrivée.

**Livré le 01/01/2027**, dans `src/flight.rs`. Deux accélérations constantes, séparées par un retournement à mi-durée, mènent à la position et à la vitesse de la cible. Le vol le plus court que permet la poussée est cherché par pas de 2 %, puis à la seconde. Le pilote peut changer de cap en vol. Un plan est périmé dès que la date, la masse ou le mouvement changent.

Approximations. Le calcul se fait par rapport au lieu de départ, et l’écart de gravité entre ce lieu et le vaisseau est négligé. La masse est constante : le propergol et la dérive ne sont pas encore comptés. Les nombres flottants donnent le même résultat sur une même machine ; entre plateformes, tolérer 1 m et 1 cm/s à l’arrivée.

## Réseaux embarqués

Chaque module déclare masse, volume, connecteurs, puissance, dissipation interne, rendement, usure, fiabilité et entretien. Le réacteur alimente le bus électrique. La propulsion puise aussi dans les réservoirs. Le recyclage alimente le support de vie en eau. Extraction, raffinage et fabrication partagent le circuit thermique avec la propulsion et l’habitat.

Pour une surface émissive A à température T en kelvins, la puissance rayonnée vaut εσA(T⁴ − T_env⁴). Sur un pas Δt, ajouter au stockage thermique (P_produite − P_rayonnée)Δt joules. Convertir en variation de température via la capacité thermique en J/K. Réduire les charges industrielles au seuil de protection, puis limiter la poussée et recalculer l’arrivée.

Essais attendus à température fixée. Perdre une aile sur deux identiques divise par deux la puissance évacuée. Un excédent de 2 MW durant 60 s ajoute 120 MJ. La console doit expliquer une limitation thermique même lorsque la puissance électrique suffit.
