# Get started

## Your first collection

1. Choose **New collection**, a name and a folder.
2. u-fetch creates the folder with its `ufetch.yaml` file and turns it into a Git repository.
3. Add a request from the menu of the tree.

Each request is a small YAML file. You can read it, review it and share it with Git like the rest of your code.

## Your first request

1. Type an address, such as `https://api.example.com/users`.
2. Press `Ctrl+Enter`.
3. Read the status, the timings, the headers and the body in the response panel.

`Ctrl+K` opens the command palette: it finds every tool, request and setting.

## Avoid repeating yourself

Put the address of the server in an environment, under the name `baseUrl`, then write `{{baseUrl}}/users`. Changing the environment changes the server for every request. See [Variables and secrets](variables.md).

## Bring your collections

**Import…** on the home screen reads the files of Postman, Insomnia, Bruno, SoapUI and many others. A report lists what could not be converted exactly. See [Import and export](import-export.md).

## Next

- [Requests and responses](requests.md)
- [Authentication](authentication.md)
- [Scripts and tests](scripts.md)
- [Automations](automations.md)
