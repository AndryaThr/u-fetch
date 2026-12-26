---
summary: The application collects nothing and sends nothing to us. Your collections, secrets and answers stay on your machine. This site sets no cookie and follows nobody.
---

# Privacy

Last change: 2026-12-26.

## The desktop application and the command

They have no account and no telemetry. They contact only the servers you ask for: the ones of your requests, your git repositories, your model provider, your proxies.

| Data                             | Where it lives                           | How to delete it                           |
| -------------------------------- | ---------------------------------------- | ------------------------------------------ |
| Collections                      | The folder you chose, as text files      | Delete the folder                          |
| History, cookies, current values | The `.ufetch/` folder of each collection | Delete this folder                         |
| Secrets and tokens               | The keychain of your system              | From the application, or from the keychain |
| Settings                         | Your user folder                         | See [Settings](../docs/settings.md)        |

What you send to a git host or to a model provider follows its own rules.

## The web application

It runs in your browser. Collections, history and settings stay in the private storage of the browser; secrets are in a vault encrypted with your passphrase. Deleting the data of the site in your browser removes everything.

Your requests leave from your browser and go straight to the servers you call. They pass through a relay or an agent only if you connect one, and that one belongs to you or to your team.

## This site

- It sets no cookie, shows no advertising and loads nothing from another domain.
- It remembers your theme and the steps you ticked in a tutorial in the storage of your browser. This never leaves it.
- As with any site, the server that sends you a page receives your IP address and the address of the page.

## Your rights and contact

You can ask what we hold about you, have it corrected or deleted, and complain to the data protection authority of your country. Write to [{{contact}}](mailto:{{contact}}).
