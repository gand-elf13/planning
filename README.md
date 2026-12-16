# Planning

Application desktop Linux (Rust + egui/eframe) pour préparer des plannings par période, compatible avec le même serveur Focus To-Do que l'application Pomodoro.

## Fonctionnalités

- Plusieurs plannings locaux nommés, chacun avec une période (début/fin) et un statut (brouillon/actif/archivé).
- Périodes de journée configurables par planning (ex. Matin 08:00-10:00, 10:00-12:00, Après-midi 14:00-16:00, 16:00-18:00).
- Calendrier en grille (jours × périodes) : glisser une tâche du backlog vers une case pour la planifier.
- Gestion complète des tâches : titre, notes, projet, tags, priorité, échéance, estimation, sous-tâches.
- Sync manuelle avec Focus To-Do (`v63/user/login` + `v64/sync`) : pull/import puis préparation locale, puis push manuel.
- Export du planning actif : HTML imprimable (prioritaire), PDF (via chromium/wkhtmltopdf si disponible), ICS, JSON, CSV.

## Compatibilité serveur

- Même serveur que l'application Pomodoro : Focus To-Do `https://www.focustodo.net/` (configurable).
- Mêmes entités : `project` (types 1000/2000/3000), `task`, `subtask`, `schedule`, `pomodoro` (lecture).
- Les blocs planifiés sont des `schedule` Focus To-Do (`endDate` ms + `interval` s).
- Sync manuelle uniquement (pas d'auto-sync). Les changements locaux restent en attente jusqu'au clic sur "Synchroniser maintenant".
- Les champs inconnus sont préservés au round-trip ; les champs local-only/response-only ne sont pas envoyés.

## Build

```sh
cargo build --release
./target/release/planning
```

Installation locale (pour l'entrée `planning.desktop`, qui utilise `Exec=planning` et `Icon=planning`) :

```sh
install -Dm755 target/release/planning ~/.local/bin/planning
install -Dm644 docs/planning-icon.svg ~/.local/share/icons/hicolor/scalable/apps/planning.svg
install -Dm644 planning.desktop ~/.local/share/applications/planning.desktop
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

## Builds CI (GitHub Actions)

Le CI GitHub construit automatiquement deux archives :

- `planning-linux-x86_64.tar.gz` (binaire Linux + documentation + icône + fichier `.desktop`)
- `planning-windows-x86_64.zip` (binaire MSVC x86_64 + documentation + icône)

Déclenchement :

- sur chaque push sur `main`,
- sur chaque pull request,
- sur les tags `v*`,
- et manuellement via l’onglet **Actions** → **Build releases** → **Run workflow**.

Les artifacts sont téléchargeables depuis l’exécution du workflow. Les tags `v*` publient les deux archives dans une release GitHub.

Sur Windows, les données sont stockées dans :

- Config : `%APPDATA%\planning`
- Données : `%LOCALAPPDATA%\planning`
- État sync : `%LOCALAPPDATA%\planning\state\sync`

La synchronisation nécessite `curl.exe` dans le `PATH` (présent par défaut sur Windows 10/11).

## Chemins XDG

- Config : `~/.config/planning/config`
- Données : `~/.local/share/planning/tasks.jsonl` (tâches/projets/sous-tâches/schedules/pomodoros)
- Plannings locaux : `~/.local/share/planning/plans.json`
- État sync : `~/.local/state/planning/sync/` (`session.json`, `meta.json`, `base.jsonl`, `conflicts.jsonl`)

## Workflow recommandé

1. Créer un planning et ses périodes.
2. Se connecter dans l'onglet Sync et cliquer "Synchroniser maintenant" pour importer projets/tags/tâches du serveur.
3. Préparer le planning localement (créer/éditer tâches, les placer dans les créneaux).
4. Exporter en HTML/PDF pour impression.
5. Cliquer "Synchroniser maintenant" pour pousser les changements vers Focus To-Do.

## Limitations

- Le serveur Focus To-Do n'a pas d'écritures conditionnelles (last-write-wins côté serveur). Le sync réduit la fenêtre mais ne peut pas l'éliminer complètement.
- La résolution de conflits est basique (conflits listés, conservation locale par défaut ; effacement manuel possible).
- Pas de minuteur Pomodoro, pas de groupes/classement, pas d'IA.
- L'export PDF dépend de `chromium`/`wkhtmltopdf` ; l'export HTML est toujours disponible et imprimable.
