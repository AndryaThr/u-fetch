# `ufetch schedule`

Registers runs with the operating system scheduler: Windows Task Scheduler, or a systemd user timer on Linux. No daemon of our own. The report directory is `<data>/schedules/<id>/`.

```bash
ufetch schedule add ./shop --cron "0 2 * * *"
ufetch schedule add ./shop/automations/nightly.auto.yaml --every 15m -e prod
ufetch schedule list
ufetch schedule runs <id>
```

## Options

<!-- options -->

### `ufetch schedule add`

Adds a schedule and registers it with the operating system.

**Arguments**

- `target`: Collection, folder or file: a path or a known name.

**Options**

- `--cron <cron>`: Cron expression with five fields: minute hour day month weekday.
- `--every <every>`: Interval: 15m, 1h…
- `-e`, `--environment <environment>`: Environment to use: a name, an identifier or a file.

### `ufetch schedule list`

Lists the registered schedules.

### `ufetch schedule disable`

Disables a schedule.

**Arguments**

- `id`: Identifier of the schedule.

### `ufetch schedule enable`

Enables a schedule.

**Arguments**

- `id`: Identifier of the schedule.

### `ufetch schedule remove`

Removes a schedule and its OS task.

**Arguments**

- `id`: Identifier of the schedule.

### `ufetch schedule runs`

Lists the reports of a schedule.

**Arguments**

- `id`: Identifier of the schedule.

<!-- /options -->
