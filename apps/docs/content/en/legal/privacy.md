---
summary: The application collects nothing on its own. We only receive the feedback you write and send. This site counts its pages without cookies and without recording your IP address.
---

# Privacy

Last change: 2026-12-26.

## The desktop application and the command

They have no account and no telemetry, not even the number of starts. They contact only the servers you ask for: the ones of your requests, your git repositories, your model provider, your proxies. The only thing they can send us is a feedback, when you write one and click “Send”.

| Data                             | Where it lives                           | How to delete it                           |
| -------------------------------- | ---------------------------------------- | ------------------------------------------ |
| Collections                      | The folder you chose, as text files      | Delete the folder                          |
| History, cookies, current values | The `.ufetch/` folder of each collection | Delete this folder                         |
| Secrets and tokens               | The keychain of your system              | From the application, or from the keychain |
| Settings                         | Your user folder                         | See [Settings](../docs/settings.md)        |

What you send to a git host or to a model provider follows its own rules.

## The web application

It runs in your browser. Collections, history and settings stay in the private storage of the browser; secrets are in a vault encrypted with your passphrase. Deleting the data of the site in your browser removes everything.

Nothing is measured inside it: no request, no click, no error.

Your requests leave from your browser and go straight to the servers you call. They pass through a relay or an agent only if you connect one, and that one belongs to you or to your team.

## Feedback you send

You can write to us from the application, from the web version or from this site. Nothing leaves before you click “Send”. The technical information is shown with its exact value, and joins your text only if its box is ticked. No request, address, answer, variable or collection name is ever added.

We use it to correct and improve u-fetch, and to answer you if you left an email address. It is not sold, not shared and not used for advertising. This is everything that is recorded:

| What                                                        | Name in the database                                                                                 |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------------------- |
| Tracking number                                             | `feedback.ticket`, `feedback.id`                                                                     |
| Type you chose                                              | `feedback.kind`                                                                                      |
| What you wrote                                              | `feedback.title`, `feedback.message`, `feedback.steps`, `feedback.expected`, `feedback.actual`       |
| Your email address, if you gave it                          | `feedback.email`                                                                                     |
| Version, system and language, if you ticked the box         | `feedback.version`, `feedback.system`, `feedback.language`                                           |
| Where it comes from: desktop, web or site                   | `feedback.source`                                                                                    |
| Date received, date closed                                  | `feedback.created_at`, `feedback.closed_at`                                                          |
| Our sorting: status, original of a duplicate, internal note | `feedback.status`, `feedback.duplicate_of`, `feedback.note`                                          |
| Fingerprint of the text, to refuse the same text twice      | `feedback.content_hash`                                                                              |
| Dates of the changes of status                              | `feedback_history.id`, `feedback_history.feedback`, `feedback_history.at`, `feedback_history.status` |

## This site

- It sets no cookie, shows no advertising and loads nothing from another domain.
- It remembers your theme and the steps you ticked in a tutorial in the storage of your browser. This never leaves it.
- It counts page views and downloads, to know what is read and which systems matter. A visit is never recorded as such: it only adds one to the totals of the day.
- Your IP address is used in memory to limit abuse and to estimate the number of visitors of the day, mixed with a random value that changes every day and is not kept. It is never written, neither in our database nor in our logs.
- This site and its web app go through Cloudflare, which carries the traffic and protects it from abuse. Cloudflare therefore sees your IP address and what passes through, feedback included, under [its privacy policy](https://www.cloudflare.com/privacypolicy/).
- If your browser sends “Do Not Track” or “Global Privacy Control”, nothing is counted.

| What is counted                                                  | Name in the database                                                                                        |
| ---------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| Pages read, by page, and clicks on “Open the web app”            | `views`, `page`, `open-app`                                                                                 |
| Estimated visitors, per day                                      | `visitors`                                                                                                  |
| Domain of the site you come from, never its full address         | `referrer`                                                                                                  |
| Language, browser family and system family                       | `language`, `browser`, `system`                                                                             |
| Downloads per day, by version, system and type of package        | `downloads`, `download-version`, `download-system`, `download-kind`                                         |
| Each download: its date and its file, without anything about you | `downloads.id`, `downloads.at`, `downloads.version`, `downloads.file`, `downloads.system`, `downloads.kind` |

## Where, and how long

Everything is stored on the server of this site, administered by one person. Copies are made every day; they are encrypted and deleted after 30 days.

- Email address: erased 90 days after the feedback is closed.
- Feedback: deleted after 24 months.
- Date of each download: erased after 13 months. Only the totals per day remain, and they say nothing about a person.

## Delete a feedback

Write to [{{contact}}](mailto:{{contact}}) with its tracking number, shown after sending. No account or identity document is needed. It leaves the copies 30 days later at most.

## Your rights and contact

You can ask what we hold about you, have it corrected or deleted, and complain to the data protection authority of your country. Write to [{{contact}}](mailto:{{contact}}).
