# Set up a project

A new workspace is a fresh checkout, without installed dependencies or your local `.env` file. Set these up once per project, and every agent starts in a folder that works.

To open a project's settings, open its menu in the sidebar and choose **Project settings**.

## Run setup commands in every workspace

Setup commands run in each new worktree before the agent starts, in order, with your login shell.

1. In **Project settings**, go to **Scripts**.
2. Under **Setup commands**, enter one command per line. For example:

   ```text
   pnpm install
   cp "$SWITCHYARD_ROOT_PATH/.env" .env
   ```

3. Click **Save scripts**.

If a command fails, the task stops before the agent starts, and you can read the output in the workspace.

## Add run scripts

Run scripts are commands you start yourself, such as a dev server or the tests. They appear in the **Scripts** tab of every workspace.

When several workspaces run the same server, their ports collide. Use `SWITCHYARD_PORT`, which is different for each workspace and stays the same over its life:

```text
pnpm dev --port $SWITCHYARD_PORT
```

## Share scripts with your team

To keep scripts in the repository, commit a `.switchyard/config.json` file:

```json
{
  "setup": ["pnpm install"],
  "scripts": [
    { "name": "dev", "command": "pnpm dev --port $SWITCHYARD_PORT" },
    { "name": "test", "command": "pnpm test" }
  ]
}
```

What you enter in **Project settings** wins over this file. See [Configuration](configuration.md#the-project-file) for the exact rules.

## Add environment variables and secrets

1. In **Project settings**, go to **Environment** and click **Add variable**.
2. Enter the name and the value.
3. Under **Available to**, choose scripts, agents or both.
4. If the value is sensitive, select **Secret**.
5. Click **Save variable**.

A secret is stored in your system's keychain and never shown again. switchyard keeps it out of its own logs, but the scripts and agents you give it to can read it.

## Save prompts as templates

If you often write the same kind of prompt, save it under **Templates**. Put variables in double braces, with an optional default after a colon:

```text
Write unit tests for {{file}}. Follow the style of {{example:src/search.test.ts}}.
```

To use it, press <kbd>⌘</kbd><kbd>K</kbd>, type the template's name, fill in the variables and choose the agent.

## Connect MCP servers

Configure a Model Context Protocol (MCP) server once, and every agent that supports it gets it.

1. In **Project settings**, go to **MCP servers and plugins** and click **Add MCP server**.
2. Enter a name and the config. For a server that runs as a program:

   ```json
   {
     "type": "stdio",
     "command": "npx",
     "args": ["-y", "PACKAGE_NAME"],
     "env": { "API_TOKEN": { "secret": "SECRET_NAME" } }
   }
   ```

   For a server on the network:

   ```json
   { "type": "http", "url": "https://mcp.example.com/mcp" }
   ```

3. Click **Save**.

Replace the following:

- `PACKAGE_NAME`: the package that contains the server.
- `SECRET_NAME`: the name of a secret from **Environment**. Never paste the value itself.

Claude Code, Gemini CLI and OpenCode support both kinds. Codex supports the first kind only. Plugins work with Claude Code only.

## Let agents start other agents

Turn on **Let agents manage workspaces**, and an agent in this project can hand work to others: it can start a workspace, check on it, send it messages and discard it.

There are limits:

- An agent can act only on workspaces it started itself.
- It can have at most five open at a time, and those can't start more.
- The same sandbox, approvals and limits apply to them.
- Only you can merge.

## What's next

- [Choose how freely agents act](approvals.md#choose-how-freely-agents-act)
- [Add a folder to the sandbox](sandbox.md#let-an-agent-write-somewhere-else)
