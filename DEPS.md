# Dépendances

| Crate | Rôle | Justification |
|---|---|---|
| `eframe` (glow, x11, wayland, default_fonts, clipboard) | GUI desktop | Même stack que l'app Pomodoro, simple, native Linux. |
| `serde` + `derive` | Sérialisation | Structures de données/JSONL/config. |
| `serde_json` | JSON | Format de données local et wire Focus To-Do. |
| `jiff` | Dates/heures | Dates civiles locales, DST correct, conversions epoch ms pour les schedules. |

Dépendances externes optionnelles :
- `curl` : appels HTTP sync (évite une dépendance HTTP/TLS Rust ; secrets passés via fichier temporaire, pas en argv).
- `chromium`/`google-chrome`/`brave`/`wkhtmltopdf` : rendu PDF depuis l'export HTML.
