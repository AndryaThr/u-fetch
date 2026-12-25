# Aide : mots
cli-help-usage = Usage:
cli-help-arguments = Arguments
cli-help-options = Options
cli-help-commands = Commands
cli-help-command = COMMAND

# Commandes
cli-command-ufetch = Sends requests and runs collections from the terminal.
cli-command-send = Sends one request and prints its response.
cli-command-run = Runs a collection, a folder, a request, an automation or a Postman file.
cli-command-import = Imports a file or a URL into a collection.
cli-command-export = Exports a collection, a folder or an environment.
cli-command-convert = Converts a file without adding it to your collections.
cli-command-fmt = Rewrites the files of a collection in their standard form.
cli-command-migrate = Rewrites a collection in the current file format.
cli-command-configure = Writes a profile with the options you give.
cli-command-settings = Reads and changes the settings.
cli-command-settings-list = Lists the settings in effect.
cli-command-settings-get = Prints one setting.
cli-command-settings-set = Changes one setting.
cli-command-settings-reset = Goes back to the default value.
cli-command-settings-edit = Opens the settings file in your editor.
cli-command-settings-path = Prints the path of the settings file.
cli-command-collections = Manages the list of collections.
cli-command-collections-list = Lists the known collections.
cli-command-collections-add = Adds an existing collection to the list.
cli-command-collections-new = Creates a collection.
cli-command-collections-clone = Clones a git repository and adds it to the list.
cli-command-collections-remove = Removes a collection from the list.
cli-command-collections-fav = Adds a collection to the favorites.
cli-command-collections-unfav = Removes a collection from the favorites.
cli-command-collections-trust = Allows the scripts of a collection to run.
cli-command-collections-untrust = Stops the scripts of a collection from running.
cli-command-collections-tag = Replaces the tags of a collection.
cli-command-collections-export = Exports the list of collections.
cli-command-collections-import = Imports a list of collections, cloning the missing ones.
cli-command-secrets = Manages the secret values of a collection.
cli-command-secrets-list = Lists the secret variables and whether they have a value.
cli-command-secrets-set = Stores a secret value, read from standard input.
cli-command-secrets-delete = Deletes a secret value.
cli-command-secrets-edit = Edits an environment’s team secrets in your editor.
cli-command-secrets-recipients = Manages who can read the team secrets.
cli-command-secrets-recipients-list = Prints your public key and the recipients.
cli-command-secrets-recipients-add = Adds a recipient and encrypts the team secrets again.
cli-command-secrets-recipients-remove = Removes a recipient and encrypts the team secrets again.
cli-command-completions = Prints the completion script of a shell.

# Options communes
cli-option-help = Prints this help.
cli-option-version = Prints the version.
cli-option-profile = Reads options from a profile: a file, or the name of one of your profiles. Repeatable, the last one wins.
cli-option-lang = Language of the messages.
cli-option-output-format = Format of the result: text, one JSON document, or one JSON object per line.
cli-option-no-color = Prints without colors.
cli-option-quiet = Prints only the result and the failures.
cli-option-verbose = Prints more details.
cli-option-environment = Environment to use: a name, an identifier or a file.
cli-option-globals = File of global variables.
cli-option-env-var = Sets an environment variable of the request: name=value. Repeatable.
cli-option-env-var-from-env = Sets a secret variable from a system variable: name=VARIABLE. Repeatable.
cli-option-global-var = Sets a global variable: name=value. Repeatable.
cli-option-timeout-request = Maximum time of a request, in milliseconds.
cli-option-insecure = Does not check the TLS certificates.
cli-option-trust = Allows the scripts for this run only.
cli-option-persist-variables = Saves the variables changed by the scripts.
cli-option-update-snapshots = Replaces the snapshots instead of comparing them.

# send
cli-option-request = Request to send: identifier, name, path in the collection or file.
cli-option-send-collection = Collection of the request: a folder or a known name. By default, the one of the current folder.
cli-option-header = Adds or replaces a header: "Name: value". Repeatable.
cli-option-include = Prints the response headers too.
cli-option-send-output = Writes the response body to a file.
cli-option-send-duration = Ends a real-time session after this long (500ms, 10s, 2m).
cli-option-send-messages = Ends a real-time session after this many received messages.

# run
cli-option-target = Collection, folder or file: a path or a known name.
cli-option-iterations = Number of iterations. By default, one per line of data.
cli-option-iteration-data = CSV or JSON file with the data of each iteration.
cli-option-delay-request = Pause between two requests, in milliseconds.
cli-option-bail = Stops at the first failure.
cli-option-reporters = Reports to produce, separated by commas.
cli-option-reporter-json-export = File of the JSON report.
cli-option-reporter-junit-export = File of the JUnit report.
cli-option-reporter-html-export = File of the HTML report.
cli-option-export-environment = Writes the environment after the run to a Postman file, without secret values.
cli-option-input = Input of the automation: name=value. Repeatable.
cli-option-input-from-env = Input of the automation read from a system variable: name=VARIABLE. Repeatable.
cli-option-from-step = Starts the automation at this step.
cli-option-resume = Continues the last interrupted run of the automation.
cli-option-run-output = File written by the automation, instead of the one it defines.

# import, export, convert
cli-option-source = File or URL to read.
cli-option-into = Adds the content to this collection or folder.
cli-option-directory = Folder of the collection.
cli-option-strict = Fails before writing if something cannot be converted exactly.
cli-option-format = Format of the result.
cli-option-output = File to write. By default, the result is printed.
cli-option-convert-output = File or folder to write.

# fmt, configure
cli-option-check = Changes nothing and fails if a file is not in its standard form.
cli-option-file = Profile to write, in YAML or JSON.
cli-option-command = Command of the profile. Its options can then be given here.
cli-option-from = Starts from an existing profile.
cli-option-default = Writes your default profile, applied to every command.

# settings
cli-option-scope = Your own settings, or those of the collection.
cli-option-collection = Collection: a folder or a known name.
cli-option-key = Name of the setting, such as requestDefaults.timeoutMs.
cli-option-value = New value. Lists and objects are written in JSON.

# collections
cli-option-name = Name of the collection.
cli-option-url = Address of the git repository.
cli-option-delete-files = Deletes the files too. Refused if work has not been pushed.
cli-option-tags = New tags. Without any, the tags are removed.
cli-option-collections-import-file = List to import, as written by the export.
cli-option-collections-import-directory = Folder where the missing collections are cloned.

# secrets
cli-option-secrets-set-name = Name of the secret variable.
cli-option-secrets-delete-name = Name of the secret variable.
cli-option-secrets-list-environment = Name or identifier of the environment. By default, all of them.
cli-option-secrets-set-environment = Name or identifier of the environment. By default, the active one.
cli-option-secrets-delete-environment = Name or identifier of the environment. By default, the active one.
cli-option-secrets-edit-environment = Environment whose team secrets to edit.
cli-option-from-env = Reads the value from this system variable.
cli-option-team = Uses the encrypted file shared with the team.
cli-option-secrets-recipients-add-name = Name of the person.
cli-option-public-key = Public key of the person, which starts with age1.
cli-option-shell = Shell to complete.

# Messages
cli-error = Error: { $message }
cli-size-b = { $value } B
cli-size-kb = { $value } KB
cli-size-mb = { $value } MB
cli-report-written = Report written: { $file }
cli-output-written =
    { $file }: { $items ->
        [one] { $items } item
       *[other] { $items } items
    } ({ $size })
cli-resume-hint = Run the same command with --resume to continue.
cli-pages =
    { $count ->
        [one] { $count } page
       *[other] { $count } pages
    }
cli-iterations =
    { $count ->
        [one] { $count } iteration
       *[other] { $count } iterations
    }
cli-collected =
    { $count ->
        [one] { $count } item
       *[other] { $count } items
    }
cli-request-skipped = A script skipped this request.
cli-import-approximations = Converted with differences: { $count }
cli-import-ignored = Not converted: { $count }
cli-imported =
    Imported { $requests ->
        [one] { $requests } request
       *[other] { $requests } requests
    } into { $path }
cli-converted =
    Converted { $requests ->
        [one] { $requests } request
       *[other] { $requests } requests
    } into { $path }
cli-file-written = File written: { $file }
cli-export-others = Other files not shown: { $files }. Use --output to write them.
cli-secrets-left-out = Secret values not written: { $count }. Use import to store them.
cli-fmt-check = Files to rewrite: { $count }
cli-fmt-done = Files rewritten: { $count }, already standard: { $unchanged }
cli-migrate-done = Files migrated: { $count }, already up to date: { $unchanged }
cli-setting-set = { $key } changed in { $file }
cli-setting-reset = { $key } removed from { $file }
cli-settings-reset = All settings removed from { $file }
cli-missing = (folder not found)
cli-collections-empty = No collection yet. Create one with ufetch collections new.
cli-collection-added = { $name } added: { $path }
cli-collection-created = { $name } created: { $path }
cli-collection-removed = { $name } removed from the list. Its files are still in { $path }
cli-collection-deleted = { $name } deleted with its files.
cli-collection-trusted = The scripts of { $name } can run.
cli-collection-untrusted = The scripts of { $name } can no longer run.
cli-collection-tagged = Tags of { $name } changed.
cli-collection-favorite = { $name } is a favorite.
cli-collection-not-favorite = { $name } is no longer a favorite.
cli-secret-prompt = Value of { $name } (it will be visible; end with Ctrl+Z then Enter, or Ctrl+D):
cli-secrets-empty = No secret variable.
cli-secret-set = Secret { $name } saved for { $environment }.
cli-secret-deleted = Secret { $name } deleted for { $environment }.
cli-secret-edited =
    { $count ->
        [0] No team secret for { $environment }.
        [one] { $count } team secret saved for { $environment }.
       *[other] { $count } team secrets saved for { $environment }.
    }
cli-public-key = Your public key: { $key }
cli-configured = Profile written for { $command }: { $file }
# scan
cli-command-scan = Scans files or the git index for secrets.
cli-option-paths = Files or folders to scan. By default, the current folder.
cli-option-staged = Scans only the files staged in git.
cli-scan-clean = No secret found in { $files } files.
cli-scan-found = { $count } secret(s) found in { $files } files.

# watch (plan 40)
cli-option-watch = Re-runs the target whenever a watched file changes or at a fixed interval.
cli-option-watch-path = Extra external folder or file to watch besides the collection. Repeatable.
cli-option-interval = Watch mode rerun interval: 500ms, 10s, 2m…
cli-watch-waiting = Watch mode: Ctrl+C to stop.
cli-watch-stopped = Watch mode stopped: { $runs } runs.
cli-watch-regression = Regression: { $tests }
cli-watch-test-failed = ✗ { $name } — { $error }
cli-option-import-fetch-schemas = Downloads the schemas that the WSDL cites, without listing them first.

# mcp (plan 52)
cli-command-mcp = Lets AI agents list and send the requests of a collection, as an MCP server.
cli-option-workspace = Collection to expose: a folder or a known name. Repeatable. By default, the current folder.
cli-option-mode = What agents may do. By default, the “mcp” section of ufetch.yaml, else execute.
cli-option-http = Listens on 127.0.0.1 instead of standard input and output.
cli-option-port = Port of the HTTP mode. 0 picks a free one.
cli-mcp-listening =
    MCP server listening: { $url }
    Token (Authorization: Bearer): { $token }
    Ctrl+C to stop.
cli-command-docs = Generates a standalone static HTML API documentation.
cli-docs-done = Documentation written to { $path } ({ $requests } requests).
cli-command-schedule = Schedules runs of a collection, folder or automation with the OS scheduler.
cli-command-schedule-add = Adds a schedule and registers it with the operating system.
cli-command-schedule-list = Lists the registered schedules.
cli-command-schedule-disable = Disables a schedule.
cli-command-schedule-enable = Enables a schedule.
cli-command-schedule-remove = Removes a schedule and its OS task.
cli-command-schedule-runs = Lists the reports of a schedule.
cli-option-cron = Cron expression with five fields: minute hour day month weekday.
cli-option-every = Interval: 15m, 1h…
cli-option-id = Identifier of the schedule.
cli-option-report-dir = Directory where timestamped reports are written.
cli-schedule-added = Schedule { $id } created for { $target }.
cli-schedule-row = { $id } { $state } { $schedule } { $target }


# Mock server (plan 55)
cli-command-mock = Serves a local mock from examples, specs and mock rules.
cli-option-mock-collection = Collection to serve: a folder or a known name.
cli-option-mock-port = Port of the mock server. 0 picks a free one.
cli-option-mock-host = Interface to listen on. By default 127.0.0.1 (local only).
cli-option-mock-record = Real API to proxy: each response is recorded as an example.
cli-mock-listening = Mock server listening on { $url } (port { $port }).
# plugins
cli-command-plugins = Manages WebAssembly plugins.
cli-command-plugins-list = Lists the installed plugins, their access and their state.
cli-command-plugins-install = Installs a plugin from a folder or a ZIP archive.
cli-command-plugins-remove = Uninstalls a plugin and deletes its data.
cli-command-plugins-enable = Activates a plugin everywhere, or in one collection.
cli-command-plugins-disable = Deactivates a plugin everywhere, or in one collection.
cli-option-plugins-list-collection = Collection whose activation to show.
cli-option-plugins-install-source = Folder of the plugin, its plugin.yaml, or a ZIP archive.
cli-option-plugins-install-grant = Granted access, as the plugin asks for it (network:host, files:folder, env:NAME). Can be repeated.
cli-option-plugins-remove-id = Identifier of the plugin.
cli-option-plugins-enable-id = Identifier of the plugin.
cli-option-plugins-disable-id = Identifier of the plugin.
cli-option-plugins-enable-collection = Collection to activate it in. By default, everywhere.
cli-option-plugins-disable-collection = Collection to deactivate it in. By default, everywhere.
cli-plugins-empty = No plugin installed.
cli-plugin-asks = { $name } asks for this access:
cli-plugin-installed = { $name } installed. To activate it everywhere: ufetch plugins enable { $id }
cli-plugin-removed = Plugin { $id } uninstalled.
cli-plugin-enabled = Plugin { $id } activated.
cli-plugin-disabled = Plugin { $id } deactivated.
cli-plugin-state-everywhere = active everywhere
cli-plugin-state-collection = active in the collection
cli-plugin-state-off = inactive
# load tests
cli-command-load = Runs a load test on a request, a folder, an automation or a URL.
cli-option-load-target = Request, folder, automation, *.load.yaml file or URL. A JSON report is read again without sending anything.
cli-option-load-vus = Virtual users working at the same time.
cli-option-load-duration = How long to run: 30s, 5m, 1h.
cli-option-load-iterations = Number of full passes of the scenario, shared by the virtual users.
cli-option-load-rate = Requests per second to start, whatever the response times are.
cli-option-load-stage = Ramp stage, as duration:target (30s:50). Repeat it to chain stages. The target is a number of virtual users, or a rate with --rate.
cli-option-load-threads = Sending threads. By default, one per core.
cli-option-load-max-error-rate = Highest error rate accepted, in percent. 0 by default.
cli-option-load-max-p50 = Highest p50 latency accepted, in milliseconds.
cli-option-load-max-p90 = Highest p90 latency accepted, in milliseconds.
cli-option-load-max-p99 = Highest p99 latency accepted, in milliseconds.
cli-option-load-min-rps = Lowest rate accepted, in requests per second.
cli-option-load-label = Name of the measured version (branch, tag…), kept in the report.
cli-option-load-reporter-json-export = File to write the JSON report to.
cli-option-load-reporter-html-export = File to write the HTML report to.
cli-option-load-compare = JSON report to compare the result with. A regression makes the command fail.
cli-option-load-tolerance = Change accepted when comparing, in percent.
cli-option-load-export-k6 = Writes the test as a k6 script to this file, and sends nothing.
cli-load-progress = { $seconds } s — { $requests } requests, { $rps }/s, { $errors } errors, { $active } active
cli-load-done = { $seconds } s, { $vus } virtual users, { $iterations } iterations, { $size } received
cli-load-realtime = { $connections } connections opened, { $refused } refused, { $lost } lost, { $rate } messages received per second
cli-load-dropped = { $count } starts dropped: every virtual user was busy. Raise --vus to reach the requested rate.
cli-load-breach = ✗ { $metric }: { $value } (limit { $limit })
cli-load-regressions = { $count ->
    [0] No regression.
    [one] One regression.
   *[other] { $count } regressions.
}

# Local agent of the web version (plan 67)
cli-command-serve = Serves the web interface on this computer, with everything the desktop application can do.
cli-option-serve-port = Port of the agent. 0 picks a free one.
cli-option-serve-allow-origin = Other web address allowed to use the agent, such as https://fetch.example.com. Repeatable.
cli-option-serve-relay = Run a team relay instead: it only forwards HTTP requests, for members who have a token and to the hosts in --allowed-hosts.
cli-option-serve-host = Address the relay listens on.
cli-option-serve-allowed-hosts = Host the relay may reach: api.example.com, *.example.com or host:port. Repeatable, or separated by commas.
cli-option-serve-tokens = File of the members of the team, one per line: a name, a space, a token of at least 20 characters.
cli-serve-relay-listening = Relay on { $url }
cli-serve-relay-token = Give each member the link { $url }/#relay=<token>. Put an HTTPS proxy in front of the relay: tokens and requests pass through it. Ctrl+C stops the relay.
cli-serve-listening = Open { $url }
cli-serve-token = This link lets a page act for you, with your files and your secrets: do not share it. Ctrl+C stops the agent.
