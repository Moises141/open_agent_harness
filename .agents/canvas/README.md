# Canvas pool

Shared drop zone for every agent. Put files here when another agent (or a human) needs the same artifact.

```
.agents/canvas/
  pool.yaml          # index of shared items (append-only entries)
  text/              # notes, transcripts, JSON, YAML, markdown
  images/            # screenshots, diagrams, photos
  audio/             # recordings, voice notes, clips
```

## Rules

- Any agent may **read** the pool.
- Any agent may **add** a new file. Do not overwrite or delete another agent's item.
- Never store secrets, API keys, or `.env` contents here.
- Prefer `open-agent canvas put` so the index stays in sync.

## CLI

```powershell
.\target\release\open-agent.exe canvas list
.\target\release\open-agent.exe canvas put --from jessica --file .\notes.md --note "Auth flow sketch"
.\target\release\open-agent.exe canvas show C-0001
```
