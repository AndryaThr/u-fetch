---
summary: Write a value once and reuse it everywhere. An environment changes values for a server, and a secret stays in the keychain, out of the files.
next: authentication.md, scripts.md, git.md
---

# Variables and secrets

Write `{{name}}` anywhere in a request: address, parameters, headers, body, authentication. Hover over it to see its value and where it comes from.

## Order

When a name exists in several places, the last one of this list wins, as in Postman:

1. **Globals**: shared by all your collections, on this computer.
2. **Collection**, then its folders: the closest folder wins.
3. **Environment**: the one selected at the top of the window.
4. **Data**: the current line of the file given to a run.
5. **Local**: set by a script for this request only.

On the command line, `--env-var name=value` and `UFETCH_VAR_name` win over everything.

## Initial value and current value

The **initial value** is written in the collection and shared with Git. The **current value** stays in `.ufetch/`, which Git ignores: change it freely, nobody else sees it.

## Secrets

Mark a variable as **secret** and its value leaves the file: it goes to the keychain of your system (Windows Credential Manager, or Secret Service on Linux). A colleague who opens the collection is asked for their own value.

To share a secret with a team, add the public key of each person in **Team secrets**. The value is then stored encrypted with `age` in `environments/<name>.secrets.age`, which can be committed.

In a CI job, pass the value in a variable: `UFETCH_VAR_apiKey`. See [`ufetch secrets`](cli/secrets.md) and [`ufetch scan`](cli/scan.md), which finds secrets before they reach Git.

## Protected environment

A protected environment, such as production, asks for a confirmation before each request. Agents connected to the [MCP server](cli/mcp.md) cannot use it unless you allow it.

## Generated values

Names that start with `$` give a new value each time: `{{$guid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`, `{{$randomEmail}}`, `{{$randomFullName}}`… All the dynamic variables of Postman are supported, without a network access.
