# Sync Focus To-Do

## Endpoints utilisés

- `POST v63/user/login` : authentification (account/password/client=chrome). Le mot de passe est utilisé en mémoire uniquement.
- `POST v64/sync` : pull/push delta via `timestamp` + 5 tableaux JSON (`projects`, `tasks`, `subtasks`, `pomodoros`, `schedules`).

Aucun autre endpoint n'est appelé.

## Mapping

- Projet local = `project` type 1000, dossier 2000, tag 3000. Inbox = `id-task-tasks`.
- Tâche = `task` (name, remark, projectId, tags CSV, priority 0-3, deadline, estimatePomoNum, pomodoroInterval, isFinished, state...).
- Sous-tâche = `subtask`.
- Bloc planifié = `schedule` (start = endDate - interval*1000). Un créneau place le bloc sur l'heure de début/fin du créneau.
- Pomodoro = lecture seule.

## Règles

- Premier sync : `timestamp=0`, tableaux vides, appliquer snapshot.
- Pull avant push. Le timestamp serveur n'avance qu'après écriture locale réussie.
- Dirty = différence entre local et `sync/base.jsonl`.
- Fusion : remote-only => prend remote ; local-only => garde local (poussé au prochain sync manuel) ; conflit des deux côtés => garde local et enregistre un conflit.
- Champs inconnus préservés (`flatten` serde). Champs local-only/`isDeleted` retirés avant envoi (`wire_value()`).
- Erreurs `-1/-2/-9` => login requis. Erreurs réseau/HTTP => transitoire, pas d'avance du curseur.

## Limite connue

Le serveur n'a pas de verrouillage/ETag par enregistrement. Une écriture concurrente peut être écrasée côté serveur (last-write-wins). Le mode manuel + pull avant push réduit le risque.
