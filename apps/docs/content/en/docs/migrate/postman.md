# Move from Postman

## 1. Export from Postman

- **Everything**: in the settings of your Postman account, export your data. You get one ZIP or JSON file with your collections and environments.
- **One collection**: in its menu, export it in the v2.1 format. Export its environments too.

## 2. Import

Choose **Import…** and give the file. An account export creates one collection for each of yours. Import the environments into the collection that uses them.

## What you find again

| In Postman                    | In u-fetch                                         |
| ----------------------------- | -------------------------------------------------- |
| Collection, folders, requests | The same, one file per request                     |
| Pre-request and test scripts  | The same scripts, unchanged                        |
| Examples                      | Examples of the request                            |
| Environments, globals         | Environments, globals; secrets go to the keychain  |
| Initial and current value     | The same: only the initial value is shared         |
| Collection Runner, Newman     | **Run collection**, [`ufetch run`](../cli/run.md)  |
| Workspace, sharing            | A Git repository                                   |
| Mock server                   | [Mock server](../mock.md), on your computer        |
| Monitor                       | [`ufetch schedule`](../cli/schedule.md) or your CI |
| Visualizer                    | `pm.visualizer`                                    |

## What to check

1. Read the report of the import.
2. Read the scripts, then choose **Approve scripts**. Until then, they do not run.
3. Fill in the secrets asked for: Postman does not always export them.

Not available: `pm.vault`, packages downloaded by a script (`npm:`, `jsr:`), and the features tied to the Postman cloud.

## Try before you move

`ufetch run` reads a Postman collection without converting it, in place of Newman:

```bash
ufetch run shop.postman_collection.json -e staging.postman_environment.json
```

To go back, export the collection in the Postman v2.1 format.
