# Custom agent configs

Any command line agent can run in switchyard from a small JSON config (spec 0015). Add one on the Agents screen: paste a config, or start from the template. Share yours by adding a file here.

| Field | Meaning |
|---|---|
| `name` | The name shown in switchyard. |
| `program` | A command on your `PATH` (like `pk`) or an absolute path. Nothing else runs. |
| `args` | Arguments. `{prompt}`, `{model}`, `{cwd}` and `{session}` are filled in; an argument whose placeholder is empty is left out. |
| `prompt` | `arg` (the prompt goes into `{prompt}`), `type` (typed into the terminal once the agent starts), or `none`. |
| `resume_args` | Added before `args` to resume a session, with `{session}`. |
| `version_args` | How detection checks it runs. Default `--version`. |
| `env` | Extra environment variables. |
| `status.running`, `status.waiting`, `status.approval` | Text in the output that means working, waiting for you, or asking permission. |
| `status.quiet_ms` | Quiet this long after output means waiting for you. Default 3000, `0` turns it off. |
| `status.approve_keys`, `status.deny_keys` | Keys typed to answer a permission prompt. Default `y` and `n`, each with Enter. |
| `status.session_prefix` | A line starting with this reports the next word as the session id. |
| `stop_keys` | Keys typed to stop it gently. Default Ctrl C. |
| `success_codes` | Exit codes that mean finished. Default `[0]`. |

Examples: [pk.json](pk.json), [aider.json](aider.json).
