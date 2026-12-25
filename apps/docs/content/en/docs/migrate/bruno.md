# Move from Bruno

Bruno also keeps collections in files. u-fetch reads its YAML format, OpenCollection.

## 1. Prepare the collection

If your collection has `.bru` files, convert it to the YAML format in Bruno, or export it as an OpenCollection file. `.bru` files are not read.

## 2. Import

- In the application, choose **Import…** and give the exported YAML file.
- On the command line, give the file or the folder that contains `opencollection.yml`:

```bash
ufetch import ./my-bruno-collection --directory ./shop
```

## What you find again

| In Bruno                      | In u-fetch                               |
| ----------------------------- | ---------------------------------------- |
| Folders, requests             | The same, one file per request           |
| Environments                  | Environments; secrets go to the keychain |
| `bru.*`, `req`, `res` scripts | The same scripts, with `dialect: bru`    |
| Git repository                | A Git repository, with a merge by field  |
| `bru run`                     | [`ufetch run`](../cli/run.md)            |

## What to check

- **Variables read from the system**, `{{process.env.NAME}}`, have no equivalent. Replace each one with a secret variable of the environment; `UFETCH_VAR_NAME` then gives its value in a terminal.
- Read the report, then the scripts, then choose **Approve scripts**.

To go back, export the collection in the Bruno format.
