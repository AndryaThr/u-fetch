# `ufetch configure`

Give the options of the command itself. An existing profile is completed. An argument such as the target is given by its name: `--target ./shop`.

```bash
ufetch configure ci.profile.yaml --command run --environment staging --bail
ufetch configure ci.profile.yaml --iterations 5
ufetch configure --default --command run --reporters cli
```

## Options

<!-- options -->

Writes a profile with the options you give.

**Arguments**

- `file`: Profile to write, in YAML or JSON.

**Options**

- `--command <command>`: Command of the profile. Its options can then be given here.
- `--from <from>`: Starts from an existing profile.
- `--default`: Writes your default profile, applied to every command.

<!-- /options -->
