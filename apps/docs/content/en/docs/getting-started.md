---
summary: Install u-fetch, send a request, then keep it in a collection your team can share. Count ten minutes. Tick each step as you go: your progress stays in this browser.
next: requests.md, scripts.md, automations.md, import-export.md
---

# Quick start

:::prerequisites

- A computer with Windows or Linux. To try without installing anything, open the [web version](web.md): the first four steps work there too.
- [Git](https://git-scm.com/downloads), only for the last step.

:::

:::steps

### Install u-fetch

:::tabs

### Windows

Download the installer from the [downloads page](/downloads/) and run it. The portable archive needs no installation: extract it and open `u-fetch.exe`.

### Linux

Download the package of your distribution from the [downloads page](/downloads/), then:

```sh
sudo apt install ./u-fetch.deb   # Debian, Ubuntu
sudo dnf install ./u-fetch.rpm   # Fedora
```

:::

### Create a collection

On the home screen, choose **New collection**, give it a name and a folder. The collection is that folder: u-fetch writes a `ufetch.yaml` file in it, and one small file for each request.

### Send your first request

1. Next to the name of the collection, press **+**, then **New request**. Call it `Users`.
2. Type this address:

```text
https://jsonplaceholder.typicode.com/users
```

3. Press **Send**, or `Ctrl+Enter`.

The answer appears below: its status, its duration, its headers and its content.

:::tip

`Ctrl+K` opens the command palette. It finds every tool, request and setting.

:::

### Put the server in an environment

Rather than repeating the address of the server, name it once.

1. Open **Variables and environments**, on the left bar.
2. Create an environment called `Test`, with a variable `baseUrl` that is `https://jsonplaceholder.typicode.com`.
3. Select `Test` at the top of the request, and change its address to `{{baseUrl}}/users`.

With a second environment, the same requests go to another server. Hover over a variable to see its value.

### Check the answer by itself

In the **Scripts** tab of the request, under **Post-response**, write:

```js
pm.test("ten users", () => {
  pm.expect(pm.response.json()).to.have.lengthOf(10);
});
```

Send again: the **Tests** tab of the response shows the result. If u-fetch asks you to approve the scripts of the collection, read them, then accept.

### Share the collection with git

1. Open **Git**, on the left bar.
2. Under the remotes, add the address of an empty repository of your team.
3. Choose **Stage all**, write a message, then **Commit** and **Push**.

Your colleagues clone the repository from the home screen of u-fetch. Secrets are not in it: they stay in the keychain of each person.

:::

:::success

You have a collection that can be tested and reviewed. The same folder also runs in a terminal, with [`ufetch run`](cli/run.md).

:::
