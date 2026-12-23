# `ufetch scan`

Finds tokens, keys and passwords before they reach git. The command reads the files you give it (the current folder by default) or the files staged in git, prints each match with its fingerprint and exits with code 1 as soon as a secret is found. The secret value itself is never printed.

```bash
ufetch scan ./shop
ufetch scan --staged
ufetch scan collection --output-format json
```

A known false positive can be exempted with its fingerprint in the manifest:

```yaml
secretScan:
  allow:
    - 6eb1df844199cb7e2fa1c091fa942d4a9f06860686f013ac2019a2a2fdb3f4eb
```

## Git hook

`ufetch scan --staged` fits in the pre-commit hook of a collection to block a commit:

```sh
#!/bin/sh
ufetch scan --staged
```

Copy this script to `.git/hooks/pre-commit` (or set `core.hooksPath`) and make it executable. The application also scans before its own commits when `git.scanBeforeCommit` is enabled (it is by default). In the u-fetch repository itself, `cargo xtask hooks` installs the project's hooks.

## Options

<!-- options -->

Scans files or the git index for secrets.

**Arguments**

- `paths`: Files or folders to scan. By default, the current folder.

**Options**

- `--staged`: Scans only the files staged in git.

<!-- /options -->
