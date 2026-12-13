# Open a pull request

If your team reviews on GitHub, push the agent's branch and open a pull request instead of merging locally. switchyard then follows the CI checks, and can hand a failure back to the agent.

## Before you begin

- The repository needs a remote.
- Install the [GitHub CLI](https://cli.github.com) and sign in with `gh auth login`. Without it, you can still push the branch and open the pull request in your browser.

## Open the pull request

1. Open the workspace and press <kbd>⌘</kbd><kbd>5</kbd> for the **Pull request** tab.
2. If there are uncommitted changes, write a message and click **Commit changes**.
3. Click **Push branch**, and confirm. switchyard never force pushes.
4. Click **Draft with the agent** for a title and description, then edit them.
5. Click **Open pull request**. To open it as a draft, select **Open as a draft pull request** first.

## Follow the checks

The tab lists every check as running, passed, failed or skipped. When one fails:

1. Click **Open log** to read it.
2. Click **Ask the agent to fix**. The agent gets the log as its next message.
3. Review the fix, commit it and push again.

## What's next

- [Review and merge](review.md)
- [Set up your project](project-setup.md)
