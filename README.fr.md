# WTF Keeper — Boîte à outils de configuration de World of Warcraft Retail

[简体中文](README.md) · **Anglais** · [繁體中文](README.zh-TW.md) · [Русский](README.ru.md) · [Deutsch](README.de.md) · [Français](README.fr.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

WTF Keeper est une application Windows portable et hors ligne écrite en Rust. Il audite, sauvegarde, nettoie, synchronise et rend compte de la configuration `_retail_` WTF. L'exécutable est autonome ; il ne télécharge pas de données et ne modifie pas le registre.

## Commencez ici

1. Fermez World of Warcraft et CurseForge ou tout autre gestionnaire de modules complémentaires susceptible d'écrire des fichiers WTF.
2. Exécutez `WTFKeeper-i18n.exe` à partir du dossier `dist`.
3. Confirmez le dossier `_retail_` et la racine de sauvegarde. La racine de sauvegarde par défaut est `%LOCALAPPDATA%\WTFKeeper\Backups` ; l'outil refuse le dossier du jeu, ses parents, ainsi que le dossier/ancêtres de l'outil EXE.
4. Choisissez la langue de l'interface dans le sélecteur en haut à droite : chinois simplifié, chinois traditionnel, anglais, russe, allemand, français, japonais ou coréen.
5. La numérisation est en lecture seule. Rien n'est supprimé, lié ou écrasé jusqu'à ce que vous cochiez les éléments, appuyiez sur le bouton d'action et confirmiez une seconde fois.
6. Utilisez **Sauvegarde et restauration** pour récupérer des éléments individuels. Chaque écriture crée d'abord un instantané horodaté.

> Fermez le jeu avant toute écriture. Les véritables modifications de fichiers externes sont détectées ; l'outil ne clique jamais sur « confirmer » pour vous.

## Pages principales

| Pages | Objectif |
|---|---|
| A — Personnages | Auditez les variables enregistrées par caractère, détectez les dossiers de personnages suspects, sauvegardez l'intégralité du dossier de personnages et restaurez-le. |
| P — Plugins installés | Répertoriez les projets de plugins installés avec le type/description de la table des matières localisée, le lien CurseForge et les entrées de plate-forme pour Newbie Box, Black Box Workshop et NetEase DD. Cochez les projets pour exporter uniquement ceux sélectionnés. |
| S — Synchronisation des rôles | Synchronisation de la configuration sémantique d'un caractère source vers plusieurs cibles. Ceci n'est pas un lien ni une copie brute. |
| F — Sauvegarde complète | Créez un ZIP contenant `Interface/`, `WTF/`, `Fonts/` et un inventaire PDF généré avant compression ; restaurer une archive sélectionnée avec vérification. |
| B — SV résiduelle | Recherchez les SavedVariables appartenant à des plugins supprimés ou inconnus, sauvegardez par plugin et nettoyez de manière sélective. |
| C — Modules complémentaires inutilisés | Recherchez les modules complémentaires inactifs plus longtemps qu'un seuil configurable, sauvegardez le dossier du module complémentaire et ses SavedVariables, puis supprimez ou restaurez en tant qu'unité. |
| D — Synchronisation SV du compte | Liez les répertoires SavedVariables au niveau du compte avec les jonctions NTFS, réécrivez éventuellement les paramètres les plus récents et restaurez par compte. |
| Sauvegarde et restauration | Inspecter chaque événement et élément ; restaurer les éléments sélectionnés ; exportez Markdown, CSV ou PDF avec tous les détails de l'événement. |
| Aide | Flux de travail intégré à l'application, notes de sécurité et limites, consultables par la langue active. |

## S — synchronisation de la configuration des rôles sémantiques

- Sélectionnez une source et plusieurs cibles. Seuls les caractères dotés d'un dossier SavedVariables par caractère peuvent être des cibles. Les boutons sélectionnent toutes les cibles actuellement visibles, effacent tout ou inversent la sélection visible.
- Pour chaque plugin actif `.lua` appartenant à la source, copiez les paramètres sélectionnés sur chaque cible et personnalisez les jetons d'identité : `Character - Realm`, `Character-Realm`, le nom du personnage, et `Player-GUID` lorsque les deux GUID sont connus.
- Le remplacement s'effectue en un seul passage et commence par le jeton le plus long, de sorte qu'un nom de cible contenant le nom de la source n'est pas réécrit deux fois. Les paramètres correspondent ; l’identité de la cible reste différente.
- Une cible n'ayant jamais chargé de module complémentaire n'a pas encore de `.lua` : le fichier source personnalisé est quand même créé. Les fichiers complémentaires destinés à la cible uniquement et les fichiers `.bak` sont conservés.
- Pour AceDB `profileKeys` au niveau du compte standard, le profil sélectionné du personnage cible est remplacé par le profil sélectionné par la source ; les entrées manquantes sont insérées. Les dépendances requises ne sont pas exécutées par Lua.
- **Sauvegarde complète :** avant l'écriture, l'instantané S sauvegarde l'intégralité du dossier de caractères de chaque cible, pas seulement `SavedVariables`. Cela inclut `AddOns.txt`, `config-cache.*`, `chat-cache.*`, `click-bindings-cache.*`, `macros-cache.*`, les fichiers de mise en page et les dossiers imbriqués. Il sauvegarde également chaque fichier de mappage au niveau du compte concerné. Sync écrit uniquement les fichiers `.lua` et `profileKeys` actifs ; les fichiers d'exécution mis en cache sont protégés par la sauvegarde et non copiés à partir de la source.
- **Junction-safe :** si plusieurs dossiers SavedVariables au niveau du compte sont des jonctions vers le même dossier physique, ils sont canonisés et traités comme un seul fichier : un plan, une sauvegarde, une écriture. Cela évite les fausses erreurs de « modification simultanée » après la synchronisation D. Un véritable changement externe échoue et recule encore.
- **Réactif à la progression :** S s'exécute dans un thread en arrière-plan. L'interface graphique continue de repeindre et affiche l'étape, les décomptes et le pourcentage (ou une barre animée indéterminée lors de la copie de la sauvegarde). L'analyse, la sauvegarde, la synchronisation par plugin, les mises à jour du mappage de compte et la vérification par relecture sont affichées. Les autres écritures et nouvelles analyses sont verrouillées jusqu'à leur fin.
- Tout échec d'écriture/vérification restaure automatiquement tous les dossiers cibles et fichiers de mappage à partir de l'instantané S. Les futurs manifestes ayant échoué sont marqués `failed_rolled_back` ou `failed_rollback_failed`.
- Limites : les fichiers au niveau du compte non UTF-8 et les formats de profil cryptés/binaires/privés non standard sont ignorés au lieu d'être devinés. Le remplacement du jeton de nom modifie également ce jeton dans le texte de discussion/journal copié. Aucun code Lua n'est exécuté.

## F — sauvegarde complète de la configuration

L'inventaire PDF est généré avant le ZIP et comprend les modules complémentaires inclus, les fichiers de configuration de caractères, les SavedVariables et les polices par module complémentaire. Le ZIP stocke `Interface/…`, `WTF/…`, `Fonts/…` et `WTFKeeper_全量备份报告.pdf` sous `FullBackups/WTF_Full_<timestamp>.zip`. La restauration valide les chemins d'archive, extrait dans la zone intermédiaire sous la racine de sauvegarde, crée un instantané de sécurité R des trois dossiers actuels, les remplace, vérifie les hachages d'arborescence, puis supprime l'archive utilisée. Les instantanés R restent à annuler.

## P — plugins installés, regroupements, liens et rapports

- Une ligne par projet CurseForge. Différents dossiers/modules locaux avec le même `X-Curse-Project-ID` sont fusionnés. Les modules sans ID en héritent via `RequiredDeps` / `Dependencies`. Tous les dossiers locaux du groupe sont répertoriés ; les modules complémentaires non identifiables restent séparés.
- Le type préfère `Category-zhCN`, `Category`, les métadonnées de groupe, puis les conseils de chargement/dépendance. La description préfère `Notes-zhCN`, `Notes`, `Description`. Les codes de couleur TOC sont supprimés ; une description manquante est indiquée explicitement. Le tableau tronque visuellement les longues descriptions et affiche le texte intégral au survol ; les rapports contiennent le texte intégral.
- **CurseForge :** lien de projet à partir d'un identifiant de projet numérique/slug ou d'un champ de site Web CurseForge ; sinon, un lien officiel de recherche de nom est clairement indiqué.
- **Newbie Box :** lien de recherche officiel sur site avec le nom du plugin, en utilisant le paramètre public `kw`.
- **Atelier Black Box :** page d'accueil officielle ; sa bibliothèque de modules complémentaires est une fonctionnalité client de bureau sans URL publique fiable par module complémentaire pouvant être dérivée des données locales de la table des matières. Recherchez le nom du projet affiché dans le client.
- **NetEase DD :** entrée officielle de la bibliothèque de plugins WoW ; recherchez le nom du projet affiché dans la page/bibliothèque client.
- Les fichiers TOC ne contiennent pas d'identifiants pour ces trois plateformes chinoises. L'outil reste hors ligne et ne crée pas de pages de détails directes : Newbie Box utilise une véritable URL de recherche officielle ; Les liens Black Box et NetEase DD sont étiquetés comme entrées officielles de la plateforme avec un indice de recherche de nom.
- P a une recherche floue, des filtres, des en-têtes collants, sélectionnez tout ce qui est visible, clair et inversé. Seuls les projets cochés sont exportés. Les colonnes Markdown/CSV/PDF incluent le nom, le type, la description, quatre liens de plateforme, l'ID du projet, tous les dossiers regroupés, la version, l'auteur, la taille, le nombre de fichiers et la provenance des liens.

## Fonctionnalités partagées

- **Rétention :** au démarrage, chaque sauvegarde de type `A/B/C/D/R/S` et `F` complète conserve les cinq dernières ; les plus anciens sont supprimés en premier. Seule la passe de démarrage effectue la rétention automatique.
- **Restauration :** vérifie le type, l'existence et la cible SHA-256/tree/link après la restauration. Une restauration entièrement vérifiée supprime la sauvegarde utilisée ; la restauration partielle conserve les éléments restants. Avant d'écraser les chemins existants, un nouvel instantané de sécurité R est créé.
- **Rapports :** Markdown, CSV et PDF uniquement. La sauvegarde et la restauration exportent les aperçus des événements, les lignes d'archives complètes, les catégories/étiquettes/compte/domaine/caractère/plugin/type de racine/chemin/nombre de fichiers/octets/SHA-256/cible de lien par élément et les journaux d'écriture D/S. D'autres pages exportent leurs données actuelles. Le PDF intègre une police Windows CJK ; lorsqu'il n'est pas disponible, il indique un avertissement de police.
- **Thème et lisibilité :** le thème sombre à contraste élevé est par défaut ; une bascule passe à un thème clair. Les couleurs réelles du texte egui normal et `strong` sont testées pour le contraste sur les surfaces de l'arrière-plan, du panneau et de la carte, ainsi que sur les boutons, badges et liens. Sept tables de données utilisent des en-têtes `TableBuilder` collants ; le défilement horizontal extérieur ne cache plus la dernière ligne derrière la barre d'état.
- **Recherche et filtrage :** chaque page de données et aide comporte une recherche de sous-séquence floue insensible à la casse (plusieurs jetons d'espacement sont ET), ainsi que des filtres spécifiques à la page et des décomptes affichés/totaux. Le filtrage ne modifie jamais les sélections masquées. S select-visible/invert affecte uniquement les cibles visibles ; clear supprime tout.
- **En-têtes collants et dégagement inférieur :** Les en-têtes A/P/S/F/B/C/D restent épinglés pendant le défilement des lignes. Les lignes ont une hauteur suffisante pour le texte enveloppé ; La hauteur de la table réserve de l'espace pour les lignes d'action au-dessus du panneau d'état.
- **Sauvegardes et confidentialité :** les instantanés et les rapports contiennent des identifiants de compte/personnage locaux. Ils sont sensibles ; ne les téléchargez pas. Tout fonctionne localement et aucune télémétrie n'est envoyée.

## Limites et sécurité

- Heuristique hors ligne : l'outil ne connaît pas l'état de l'armurerie en direct, l'état d'activation des modules complémentaires ou l'heure réelle de dernière utilisation. A utilise des preuves de liste locale/SavedInstances ; B est « non réclamé par les modules complémentaires installés », et non une preuve de suppression ; C utilise le mtime SavedVariables récent ; D écrit des fichiers entiers sans analyser les tables Lua ; S gère uniquement la personnalisation au niveau des fichiers et la norme `profileKeys`.
- Les liens D permettent à plusieurs comptes de partager un répertoire physique. Toute écriture de compte affecte tous les comptes liés. Seules les cibles de jonction NTFS qui sont des répertoires ordinaires sont gérées ; ne courez pas avec le jeu en écrivant WTF en même temps.
- Seul `_retail_` est traité. Version portable Windows ; aucun programme d'installation et aucune écriture dans le registre.
- Les polices contenues dans la sauvegarde complète couvrent le dossier `Fonts`, et non `Fonts.bak`.

## Construction et tests

Exigences : MSVC stable contre la rouille. La construction hors ligne utilise le cache Cargo local du projet tel que configuré dans les notes de construction de ce référentiel.

```powershell
cd wow-wtf-tool
$env:CARGO_HOME = "$PWD\.cargo-home"
cargo test --offline -- --test-threads=1
cargo build --release --offline
```

La suite utilise des luminaires temporaires isolés, jamais du vrai WTF. Il couvre les flux A/B/C/D/F/S, la restauration et la restauration, la conservation, les rapports, les alias de jonction de répertoire, la sauvegarde de caractères entiers, les rappels de progression, les métadonnées/liens de plate-forme de plug-in installés groupés, le contraste, les en-têtes persistants, la recherche floue et les contrôles de filtre par page. Dernière version : 15 tests plus le test de couverture i18n.

La localisation du runtime est intégrée dans l'EXE. `locales/*.json`, `src/i18n_data.rs` et `tools/localize.py` conservent les ressources d'interface utilisateur traduites reproductibles pour le développement.
