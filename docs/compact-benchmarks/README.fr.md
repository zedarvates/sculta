# Sculta avec trois agents en parallèle

[English](README.md) · [Données agrégées](results.json) · [Script de calcul](report.py)

Le 20 décembre 2026, trois agents ont préparé les paramètres numériques de deux scènes Sculta. À client allégé identique, le hub a réduit le coût cloud estimé de **27,91 % sur Astror** et de **19,98 % sur le pont**. Les GLB produits en direct et avec le hub sont identiques octet par octet pour chaque étape.

![Coût estimé par trio en dollars. Astror passe de 0,017168 à 0,012376. Le pont passe de 0,007048 à 0,005640.](compact.svg)

## D’où vient le gain ?

Le parcours direct complet utilise trois sessions neuves avec leur contexte de travail habituel. Le direct allégé reprend les mêmes consignes sans outils, historique ni catalogue de compétences. Le hub allégé utilise ce même client et demande uniquement les valeurs nécessaires pour compléter la recette localement.

| Tâche | Parcours | Entrée | Dont cache | Sortie | Total tokens | Coût estimé en USD | Durée du trio |
|---|---|---:|---:|---:|---:|---:|---:|
| Astror | Direct complet | 88 445 | 26 496 | 268 | 88 713 | 0,5169104 | 8,181 s |
| Astror | Direct allégé | 596 | 0 | 310 | 906 | 0,0171680 | 5,620 s |
| Astror | Hub allégé | 582 | 0 | 193 | **775** | **0,0123760** | 5,183 s |
| Pont | Direct complet | 88 234 | 81 408 | 75 | 88 309 | 0,0901712 | 5,005 s |
| Pont | Direct allégé | 361 | 0 | 104 | 465 | 0,0070480 | 3,106 s |
| Pont | Hub allégé | 345 | 0 | 72 | **417** | **0,0056400** | 3,174 s |

Face au direct complet, le hub allégé économise 99,13 % des tokens et 97,61 % du coût estimé sur Astror. Sur le pont, les économies atteignent 99,53 % des tokens et 93,75 % du coût. **La réduction du contexte initial explique l’essentiel du gain.** À client allégé égal, le hub économise 131 tokens sur Astror et 48 sur le pont. Le cache cloud plus important sur le pont explique l’écart de coût entre les deux parcours complets.

## Deux tâches vérifiées

- **Astror** part d’une chouette mécanique dotée de quatre animations. Les agents préparent les cibles des ailes, les vecteurs de guidage et les influences du virage Bank. Le hub déduit les numéros d’image, les symétries et les poids complémentaires. Les contrôles portent sur 49 poses de chacune des deux chaînes IK de trois os. Le modèle compte 81 pièces fermées, 11 articulations, 10 maillages avec poids de peau, 20 morph targets et 102 pistes.
- **Pont adaptatif** utilise une même recette paramétrique. Les agents convertissent dimensions, marges et hauteurs. Le hub associe les valeurs aux paramètres nommés. Pour des mâts de 1,80, 2,40, 3,60 puis 2,40 m, le passage libre au centre atteint 25,28, 25,26, 25,22 puis 25,26 cm. Ce contrôle statique ne garantit ni la résistance de la structure ni le passage d’un bateau en mouvement.

Khronos ne relève aucune erreur ni aucun avertissement sur les exports comparés. Les contrôles techniques ont été rejoués. Les avis antérieurs du superviseur local ont été réutilisés après comparaison des fichiers et des indicateurs.

## Temps de calcul local

Médianes de six paires alternées, hors appels cloud et supervision. Astror inclut l’évaluation stricte et l’export, avec validation supplémentaire côté hub. Le pont utilise une session MCP avec quatre exports et une consultation du graphe.

| Tâche | Direct | Hub | Hub avec GLB validé en cache |
|---|---:|---:|---:|
| Astror | 70,25 ms | 135,26 ms | 35,92 ms |
| Pont | 190,80 ms | 197,06 ms | Non mesuré |

Le premier passage via le hub prend plus de temps dans les deux cas. Sur Astror, le cache local évite deux appels à Sculta. Il est indépendant du cache cloud des tokens. Une autre tâche de calcul était active pendant le test du pont.

## Recalculer les résultats

Depuis la racine du dépôt, exécuter `python docs/compact-benchmarks/report.py` avec Python 3.9 ou plus récent. Le script recalcule les écarts et les médianes, puis contrôle le graphique. Dans le JSON, `native`, `control` et `hub` correspondent aux trois parcours du tableau.

Chaque tâche a mobilisé **un seul trio par parcours**, dans l’ordre direct complet, hub allégé puis direct allégé. Les trois appels se chevauchent à chaque fois. Le modèle déclaré est `gpt-6.3-astra`, à effort identique pour chaque rôle entre parcours. Le direct complet du pont a précédé la correction du transport. Les trois sondes de rétablissement et les trois appels refusés sont exclus.

Le barème local suppose 8 USD par million de tokens en entrée hors cache, 0,40 USD en cache et 40 USD en sortie. Il exclut coordination, matériel et énergie. La facture réelle peut différer.

Les essais utilisent une version locale de développement et un hub externe. Le [guide de reproduction](../../examples/compact-benchmarks/README.md) permet de générer les GLB et de vérifier les paramètres localement. Le hub externe et les sessions privées restent hors du dépôt. Les données agrégées permettent de recalculer les coûts historiques. Ces résultats sur deux tâches délimitées ne permettent pas de prédire les gains en création libre ou par rapport à Blender.