---
summary: Share a collection like code: changes, branches, merges and history, with the Git and the keys of your computer. Nothing leaves without your action.
badge: desktop
next: cli/scan.md, format.md, ci/github-actions.md
---

# Git

A collection is a folder in a Git repository: its own, or the one of your project. u-fetch uses the Git installed on your computer, with your keys and your configuration. Nothing is sent without your action.

## Every day

The bar at the bottom shows the repository of the collection, the branch, the staged or changed files, and the commits to pull or push. Click it to open the **Git** tool; the buttons on the right fetch, pull or push.

Open the **Git** tool:

1. **Changes** lists the modified files. Tick files, or only some lines.
2. Write a message and commit. The secret scan reads the files first, and stops the commit if it finds a token or a password.
3. **Pull**, then **Push**.

Branches, remotes, tags, stashes, interactive rebase and the graph of the history are in the same window. Before a dangerous operation, a preview says what will be lost; **Undo** goes back one operation.

## Sign in to a repository

Your keys, your SSH agent and your credential manager are used first, as in a terminal. If an answer is missing, u-fetch shows the question asked by Git, with the repository and the key it is about:

- the passphrase of an SSH key, a user name, a password or an access token. u-fetch passes the answer to Git and does not keep it. If an SSH agent is running, a checkbox loads the key into it;
- the fingerprint of an SSH server on the first connection. Compare it with the one your host publishes before you accept it.

**Cancel** stops the operation. If the key of a known server has changed, u-fetch refuses the connection and says why.

The automatic fetch never asks anything: the bottom bar shows **Sign-in required**, and one click asks the question.

## Conflicts

Files are merged field by field, not line by line. If a colleague changes the address and you change a header, there is no conflict. When the same field was changed on both sides, you choose the version field by field.

To have the same merge with `git merge` in a terminal, choose “Install the merge driver”.

## History of a request

The menu of a request shows its versions, who changed each field, and restores an old version.

## What is never committed

The `.ufetch/` folder holds the history, the cookies and the current values of variables. The `.gitignore` file written by u-fetch leaves it out. Secrets are in the keychain of the system.
