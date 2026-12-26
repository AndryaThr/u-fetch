# Core errors: `error-<code>`, the code is stable (CoreError).
error-unknown = Unexpected error ({ $code }).
error-io = Cannot access “{ $path }”: { $message }
error-file-not-utf8 = “{ $path }” is not UTF-8 text.
error-file-unsupported = “{ $path }” is not a file type handled by this version.
error-yaml-empty = The file is empty.
error-yaml-syntax = Invalid YAML at line { $line }, column { $column }: { $message }
error-yaml-unsupported = Unsupported YAML at line { $line } ({ $feature }): anchors, aliases, tags and multiple documents are not allowed.
error-yaml-duplicate-key = Key “{ $key }” appears twice (line { $line }).
error-format-missing-field = Required field “{ $field }” is missing.
error-format-invalid = Field “{ $field }” is invalid: { $expected } expected.
error-format-too-new = This file uses format { $found }; this version of u-fetch supports up to format { $supported }. It is opened read-only.
error-order-invalid = Invalid position in the list.
error-command-argument-invalid = Invalid value for “{ $name }”: { $reason }
error-window-open-failed = Cannot open a new window: { $reason }
error-settings-invalid = Setting “{ $path }” ({ $layer }) has an invalid value “{ $value }”: it is ignored.
error-settings-scope-forbidden = Setting “{ $path }” cannot be set at the { $layer } level.
error-settings-scope-readonly = Settings of the { $layer } level cannot be modified here.
error-settings-file-invalid = Settings file “{ $path }” is unreadable: { $message }
error-settings-watch-failed = Cannot watch the settings file: { $reason }
error-theme-extends-cycle = Color schemes extend each other in a loop: { $chain }.
error-theme-not-found = Color scheme “{ $name }” not found.
error-collection-not-found = No u-fetch collection in “{ $path }” (ufetch.yaml is missing).
error-collection-dir-not-empty = The folder “{ $path }” already exists and is not empty.
error-collection-unknown = This collection is no longer in the list.
error-collection-duplicate-id = This collection is already in the list, at “{ $path }”.
error-collection-id-mismatch = This folder holds another collection ({ $found }).
error-collection-local-state-tracked = The .gitignore of this collection does not ignore .ufetch/: local state could end up in git.
error-collection-in-parent-repo = This collection is inside the git repository “{ $repo }”.
error-git-not-found = Git is not installed or not in the PATH.
error-git-failed = { $command } failed: { $message }
error-git-cancelled = Cancelled.
error-git-nothing-selected = No line selected.
error-git-partial-unsupported = This file cannot be staged partially.
error-git-nothing-to-undo = No recent operation to undo.
error-git-invalid-name = Invalid name: “{ $name }”.
error-git-invalid-url = Invalid URL: “{ $url }”.
error-git-invalid-path = Invalid path: “{ $path }”.
error-git-rebase-unknown-commit = Commit “{ $commit }” is not in the rebase range.
error-git-rebase-duplicate-commit = Commit “{ $commit }” appears twice in the rebase plan.
error-git-rebase-incomplete = The rebase plan must list every commit in the range once.
error-git-rebase-squash-first = The first commit in the plan cannot be squashed or fixed up.
error-git-rebase-empty-message = The new message for commit “{ $commit }” is empty.
error-git-rebase-in-progress = Another git operation is already in progress.
error-open-failed = Could not open the link: { $message }
error-db-failed = The local database returned an error: { $reason }
error-db-too-new = The local database comes from a newer version of u-fetch (schema { $found }, supported { $supported }).
error-item-unknown = “{ $path }” is no longer in the collection.
error-item-parent-invalid = “{ $path }” cannot contain other items.
error-item-move-invalid = “{ $path }” cannot be moved there.
error-http-timeout =
    { $received ->
        [0] The request timed out.
        [one] The request timed out. { $received } byte had been received.
        [many] The request timed out. { $received } bytes had been received.
        [other] The request timed out. { $received } bytes had been received.
       *[none] The request timed out.
    }
error-http-dns = Could not resolve the host name.
error-http-connect = Could not connect to the server.
error-http-tls = The TLS connection failed.
error-tls-expired = The server certificate has expired.
error-tls-self-signed = The server certificate is self-signed or comes from an untrusted authority. Add its authority in Settings > CA certificates.
error-tls-unknown-ca = The authority that signed the server certificate is unknown. Add it in Settings > CA certificates.
error-tls-hostname = The server certificate does not match the requested host name.
error-tls-client-cert = The server refused the connection without a valid client certificate.
error-tls-client-cert-invalid = The client certificate cannot be used: { $message }
error-tls-client-key-legacy = The private key of the client certificate uses an old PEM encryption. Convert it with “openssl pkcs8 -topk8”.
error-tls-ca-file = The certificate authority “{ $path }” cannot be read: { $message }
error-network-secret-missing = The secret “{ $name }”, needed by the client certificate or the proxy, has no value.
error-http-cancelled = The request was cancelled.
error-http-failed = The HTTP request failed: { $message }
error-http-too-many-redirects = Too many redirects.
error-http-body-write = Could not store the response body: { $message }
error-http-body-file = Could not read the file “{ $path }”: { $message }
error-http-body-outside = The file “{ $path }” must be inside the collection.
error-http-url-missing = The request URL is empty.
error-http3-unsupported = HTTP/3 does not support this: { $feature }. Choose another HTTP version for this request.
error-vars-cycle = Variable cycle: “{ $name }” keeps referring to itself (maximum depth reached).
error-vars-override-invalid = Invalid override “{ $value }”: expected name=value.
error-secret-missing = The secret “{ $name }” has no value for environment “{ $environment }”.
error-secret-store-unavailable = The OS secret store is unavailable; use UFETCH_VAR_* instead.
error-secret-store-failed = The OS secret store failed: { $message }
error-environment-unknown = Unknown environment (id “{ $id }”).
error-environment-file-invalid = This file is not an environment: { $path }.
error-vars-scope-unknown = Unknown variable scope “{ $scope }”.
error-secret-identity-invalid = Invalid age identity: { $message }
error-secret-recipient-invalid = Invalid age public key: { $key }
error-secret-team-encrypt = Could not encrypt the team secrets: { $message }
error-secret-team-decrypt = Could not decrypt the team secrets: { $message }
error-secret-team-invalid = Invalid team secrets file: { $message }
error-secret-team-no-recipient = No team secret recipient is configured (see ufetch.yaml > recipients).
error-response-not-json = The response body is not valid JSON: { $message }
error-response-jsonpath-invalid = Invalid JSONPath expression: { $message }
error-response-table-not-array = JSONPath does not select an array of objects.
error-response-expired = This response is no longer available.
error-history-failed = History error ({ $context }): { $message }
error-history-unknown = This history entry no longer exists.
error-history-replay-mode = Unsupported replay mode: { $mode }
error-cookie-invalid = Invalid cookie: { $message }
error-cookie-store-failed = Could not save the cookies: { $message }
error-codegen-unknown = Unknown code generator: { $generator }
error-history-no-source = The source request of this history entry is no longer in the collection.
error-graphql-invalid = Invalid GraphQL variables: { $message }
error-graphql-not-graphql = This request is not a GraphQL request.
error-graphql-introspection-invalid = The introspection response is not a GraphQL schema: { $message }
error-graphql-introspection-failed = Introspection failed: { $message }
error-graphql-schema-path = The schema file “{ $path }” must be inside the collection.
error-graphql-schema-read = Cannot read the schema “{ $path }”: { $message }
error-import-invalid = Cannot read this { $format } file: { $message }
error-import-unknown-format = Unrecognized format for “{ $name }” (supported: Postman, Insomnia, Bruno, Hoppscotch, Thunder Client, HTTPie, .http, OpenAPI, Swagger, WSDL, SoapUI, .proto, HAR, cURL, GraphQL schema, RAML 1.0, Paw JSON).
error-import-download-status = Download of { $url } failed with status { $status }.
error-import-nothing-pending = Nothing to import: preview a file first.
error-import-several = This file holds { $count } collections, and only one is expected here. Import it instead.
error-import-too-large = { $name } is too large to import.
error-export-unknown-format = Unknown export format: { $format }.
error-export-file-exists = { $path } already exists. Choose another folder.
error-script-skipped = The request was skipped by a pre-request script.
error-assertion-kind-unknown = Unknown assertion kind: { $kind }.
error-snapshot-invalid = Invalid snapshot file: { $path }.
error-run-data-format = Unsupported data format: { $format } (expected csv or json).
error-run-data-invalid = The data file could not be read: { $message }.
error-run-plan-empty = Select at least one request to run.
error-run-report-format = Unknown report format: { $format }.
error-run-report-failed = The report could not be produced: { $message }.
error-run-unknown = Unknown run: { $id }.

## Advanced authentication (plan 28)
error-auth-config-missing = Authentication: the “{ $field }” field is empty.
error-auth-hawk-algorithm = Unsupported Hawk algorithm: { $algorithm } (sha256 expected).
error-auth-jwt-algorithm = Unsupported JWT algorithm: { $algorithm }.
error-auth-jwt-key = The JWT key cannot be read: { $message }
error-auth-jwt-payload = The JWT payload must be a JSON object: { $message }
error-auth-jwt-sign = The JWT could not be signed: { $message }
error-auth-oauth1 = OAuth 1 signature failed.
error-auth-oauth1-key = The OAuth 1 private key cannot be read.
error-auth-oauth1-method = Unsupported OAuth 1 signature method.
error-auth-oauth1-rsa = The OAuth 1 RSA signature failed.
error-auth-oauth2-grant = Unsupported OAuth 2 grant type: { $grant }.
error-auth-oauth2-token = The server’s answer does not contain a token: { $message }
error-auth-oauth2-refused = The server refused the request ({ $reason }). { $message }
error-auth-random = The system could not generate random data.
error-auth-time = The system clock gives an invalid date.
error-auth-url-invalid = Invalid address: { $message }
error-oauth-token-crypto = The stored token cannot be decrypted. Get a new one.
error-oauth-token-key = The key that protects the tokens cannot be read from the system keychain.
error-oauth-token-needed = This request needs an OAuth 2 token. Get one from its Auth tab.
error-oauth-token-status = The token server answered with status { $status }.
error-oauth-token-fixed = This request is not set up to get an OAuth 2 token.
error-oauth-token-orphan = The configuration that obtained this token has changed or no longer exists. You can only forget the token.
error-oauth-browser = The browser could not be opened: { $message }
error-oauth-cancelled = Sign-in cancelled.
error-oauth-timeout = Sign-in took too long. Try again.
error-oauth-redirect-state = The answer does not match this sign-in. Try again.
error-oauth-redirect-port = The redirect port is not available: { $message }
error-oauth-redirect-local = The redirect URI must point to this computer, for example http://127.0.0.1:8080/callback: { $uri }
error-oauth-url-scheme = The “{ $field }” address must start with http or https ({ $scheme } found).
error-oauth-revoke-failed = The server did not revoke the token (status { $status }).

## Automations (plan 31)
error-automation-request-missing = Step “{ $step }” points to a request that no longer exists.
error-automation-scripts-blocked = This request has scripts, but the collection is not trusted. Trust it to allow scripts.
error-automation-script-failed = A script failed: { $message }
error-automation-save-secret = “{ $name }” is a secret value. Mark this variable as secret in { $environment } to save it.
error-automation-save-no-environment = “{ $name }” cannot be saved: no environment is active.
error-automation-running = This automation is already running.
error-automation-expression-invalid = This expression is not valid: { $expression } (character { $position }).
error-automation-extractor-incomplete = Step “{ $step }”: the extractor needs the field “{ $field }”.
error-automation-regex-invalid = This regular expression is not valid: { $pattern }
error-automation-xpath-invalid = This XPath is not valid: { $path }
error-automation-response-not-xml = The response is not valid XML.
error-automation-empty = This automation has no steps. Add one to run it.
error-automation-step-id-invalid = “{ $step }” is not a valid step ID. Use letters, digits, “_” and “-”.
error-automation-step-duplicate = Two steps have the ID “{ $step }”.
error-automation-step-form = Step “{ $step }” must have either a referenced request, its own request, a group of steps, conditional branches or parallel branches.
error-automation-branch-form = The “branch” of step “{ $step }” needs, for each branch, either a single “when” or a final “else: true”.
error-automation-branch-empty = A branch of step “{ $step }” has no steps. Add one.
error-automation-parallel-empty = The parallel step “{ $step }” has no branch. Add one.
error-automation-parallel-branch-empty = A branch of parallel step “{ $step }” has no steps. Add one.
error-automation-flow-field = “{ $field }” does not apply to the branch step “{ $step }”. Set it on its steps.
error-automation-join-orphan = “join” only applies to a step with parallel branches ({ $step }).
error-automation-loop-concurrency = The “concurrency” of “{ $step }” needs a loop over a list or a number of times, without “breakWhen” or “until”, and at least 1.
error-automation-override-orphan = Step “{ $step }” changes a request but does not reference one.
error-automation-extract-name = Step “{ $step }”: “{ $name }” cannot be used as an output name.
error-automation-reauth-step = Step “{ $step }” must sign in again with an earlier step that has no loop, not “{ $rerun }”.
error-automation-reference-unknown = Step “{ $step }” uses “{ $name }”, which does not exist.
error-automation-reference-later = Step “{ $step }” uses “{ $name }”, which comes from a later step.
error-automation-value-missing = “{ $name }” has no value yet. Run the step that produces it.
error-automation-step-unknown = Step “{ $step }” does not exist.
error-automation-input-missing = The input “{ $name }” needs a value.
error-automation-reauth-failed = Signing in again did not work.
error-automation-status-refused = The server answered with status { $status }.
error-automation-extract-missing = The response does not contain “{ $name }”.
error-automation-group-empty = Group “{ $step }” has no steps. Add one.
error-automation-group-field = “{ $field }” does not apply to group “{ $step }”. Set it on its steps.
error-automation-loop-form = The loop of “{ $step }” must have a single type: over a list, a number of times, while or until.
error-automation-loop-unbounded = The loop of “{ $step }” needs a maximum number of iterations.
error-automation-loop-name = Step “{ $step }”: “{ $name }” cannot name the item of a loop.
error-automation-loop-list = The loop needs a list: an array, or values separated by commas, without variables.
error-automation-loop-file = “{ $file }” must be a .csv or .json file.
error-automation-loop-file-outside = “{ $file }” is outside the collection. Put this file in its folder.
error-automation-loop-file-missing = The file “{ $file }” was not found in the collection.
error-automation-loop-file-array = “{ $file }” must contain a JSON array.
error-automation-loop-file-invalid = “{ $file }” cannot be read: { $message }
error-automation-loop-exhausted = The loop of “{ $step }” reached its maximum of { $max } iterations before its condition was met.
error-automation-pagination-field = The pagination of “{ $step }” needs the “{ $field }” field.
error-automation-pagination-unbounded = The pagination of “{ $step }” might never stop. Set a maximum number of pages, a stop condition, or the number of items per page along with the items to collect.
error-automation-pagination-stuck = The server keeps returning the same next page to “{ $step }”.
error-automation-pagination-url = The address of the next page is not valid: { $url }
error-automation-pagination-origin = The next page is on another server ({ $url }). It was not requested, to avoid sending it the authentication.
error-automation-output-from = The content of the file “{ $file }” does not exist. Use the collected items, the body or an extracted value of a step.
error-automation-output-file = “{ $file }” is not a valid file name.
error-automation-output-format = Choose the format of the file “{ $file }”.
error-automation-output-separator = The separator of the file “{ $file }” must be a single character.
error-automation-output-append = A JSON file cannot be added to. Use JSON Lines for “{ $file }”.
error-automation-output-per-page = “{ $file }” can only be written page by page for a paginated step.
error-automation-output-duplicate = The file “{ $file }” is written twice.
error-automation-output-incomplete = The “{ $step }” step did not finish: this file was not written.
error-automation-output-outside = “{ $file }” is outside the collection. Trust the collection to write there.
error-automation-output-protected = “{ $file }” is in a protected folder.
error-automation-output-write = Could not write “{ $file }”: { $message }
error-automation-output-secret = “{ $name }” is a secret value and cannot be used in a file name.
error-automation-resume-lost = The beginning of the file “{ $file }” is gone. Run the automation from the start.
error-automation-resume-changed = The automation, its inputs or the environment changed since the interruption. Run it from the start.
error-automation-resume-none = This run cannot be resumed.

# CLI
error-cli-profile-invalid = The profile { $file } cannot be read: { $message }
error-cli-profile-command =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: the command “{ $value }” does not exist.
error-cli-profile-other-command =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: this profile is for { $command }, not for { $wanted }.
error-cli-profile-key-elsewhere =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: “{ $key }” is an option of { $command }, not of { $wanted }.
error-cli-profile-key-unknown =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: unknown option “{ $key }”.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Did you mean “{ $suggestion }”?
    }
error-cli-profile-type =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: “{ $key }” must be { $expected ->
        [boolean] true or false
        [object] an object: name: value
        [list] a list
       *[other] a text
    }.
error-cli-profile-value =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: invalid value for “{ $key }”: { $value }.{ $allowed ->
        [none] { "" }
       *[other] { " " }Possible values: { $allowed }.
    }
error-cli-profile-secret =
    { $line ->
        [0] { $file }
       *[other] { $file }:{ $line }
    }: “{ $key }” looks like it contains a secret. A profile must not hold one: use env-var-from-env or a secret variable.
error-cli-option-unknown =
    Unknown option { $option }.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Did you mean “{ $suggestion }”?
    }
error-cli-value-invalid =
    Invalid value for { $option }: “{ $value }”.{ $allowed ->
        [none] { "" }
       *[other] { " " }Possible values: { $allowed }.
    }
error-cli-argument-missing = Something is missing: { $option }.
error-cli-option-conflict = { $option } cannot be used with { $other }.
error-cli-command-unknown =
    Unknown command “{ $command }”.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Did you mean “{ $suggestion }”?
    }
error-cli-command-missing = Give a command. Use --help to see them.
error-cli-usage = The command cannot be read: { $message }
error-cli-configure-command = Give the command of the profile with --command.
error-cli-collection-ambiguous = Several collections are named “{ $name }”. Use the path of the folder.
error-cli-not-a-collection = { $path } is not in a collection.
error-cli-target-unknown =
    “{ $target }” is neither a file nor a known collection.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Did you mean “{ $suggestion }”?
    }
error-cli-variable-missing = The system variable { $name } is not set.
error-cli-nothing-to-run = There is no request to run in { $target }.
error-cli-automation-only = { $option } is only for automations.
error-cli-requests-only = { $option } cannot be used with an automation.
error-cli-output-none = This automation writes no file, so --output has nothing to replace.
error-cli-request-unknown =
    Request “{ $request }” not found in the collection.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Did you mean “{ $suggestion }”?
    }
error-cli-request-ambiguous = Several requests are named “{ $name }”: { $first }, { $second }… Use one of these paths.
error-cli-convert-strict = Nothing was written: { $count } differences with the original.
error-cli-convert-same = This collection is already in the u-fetch format.
error-cli-export-environment = An environment is exported alone only for Postman, not for { $format }. Export the whole collection.
error-cli-setting-unknown =
    Unknown setting “{ $key }”.{ $suggestion ->
        [none] { "" }
       *[other] { " " }Did you mean “{ $suggestion }”?
    }
error-cli-editor-failed = The editor { $editor } could not be used: { $message }
error-cli-collection-unpushed = { $name } has work that was not pushed. Push it, or delete the folder yourself: { $path }
error-cli-environment-missing = No environment is active. Choose one with --environment.
error-cli-secret-empty = The value of { $name } is empty.
error-cli-secret-undeclared = { $name } is not a secret variable of { $file }. Declare it there with secret: true.
error-merge-not-conflicted = “{ $path }” is no longer in conflict.
error-merge-unresolved = Conflict still to resolve: { $path }
error-merge-markers = “{ $path }” still contains conflict markers (<<<<<<< and >>>>>>>).
error-merge-driver-not-found = The ufetch command was not found next to the app or in the PATH.
error-version-not-found = “{ $path }” does not exist in this version.
error-replace-regex-invalid = Invalid regular expression: { $message }
error-replace-stale = This file changed since the preview: { $path }. Preview again.
error-replace-plan-unknown = This replacement preview is no longer valid. Preview again.
error-replace-nothing-pending = There is no replacement to undo.
error-theme-builtin-readonly = The built-in color scheme “{ $name }” cannot be modified or deleted.
error-theme-invalid-id = Invalid color scheme identifier “{ $name }” (letters, digits, - and _ only).
error-theme-vscode-invalid = Could not read the VS Code theme: { $message }.
error-themes-watch-failed = Cannot watch the themes folder: { $reason }.

## Response comparison and matrix (plan 39)
error-response-diff-xml = Invalid XML for comparison: { $message }
error-response-diff-xml-dtd = A DTD is not accepted when comparing XML responses.
error-response-diff-xml-entity = Unknown XML entity: { $name }.
error-response-diff-ignore = Invalid JSONPath to ignore: { $expression } ({ $message }).
error-response-diff-no-body = This history entry has no saved body.
error-matrix-no-environment = Select at least one environment.
error-git-secret-scan = Commit blocked: { $count } potential secret(s) found. Review them or add them to the allowlist.
error-secret-scan-stale = The file changed since the scan. Scan it again.
error-secret-scan-fingerprint-invalid = Invalid fingerprint: expected a SHA-256 in hexadecimal.
error-secret-scan-convert-failed = The file would no longer be valid after conversion.
error-secret-scan-path-invalid = The path is outside the collection.

# watch (plan 40)
error-watch-no-triggers = Watch mode has no trigger: watch the collection, a path, or set an interval.
error-watch-interval-zero = The watch interval must be greater than zero.
error-watch-target-unknown = Watch target not found: { $target }.
error-watch-target-kind = { $target } is not a { $kind } target.
error-watch-path-missing = The monitored path does not exist: { $path }.
error-watch-failed = Could not watch files: { $reason }
error-cli-watch-option = { $option } is not supported with --watch.
error-cli-watch-required = --watch-path and --interval require --watch.

# temps réel (plans 41 à 44)
error-realtime-protocol = The server sent something this protocol does not allow: { $message }
error-realtime-lost = The connection was cut: { $message }
error-realtime-refused = The server refused the connection (status { $status }).
error-realtime-auth-unsupported = This authentication is not available for this protocol.
error-realtime-not-open = The connection is not open.
error-realtime-timeout = Nothing expected arrived in time.
error-realtime-too-large = A message exceeds the limit of { $limit } bytes.
error-realtime-message-unsupported = This connection cannot send this kind of message.
error-realtime-binary-invalid = The binary content is not valid base64 or hexadecimal.
error-request-cancelled = The request was cancelled.
error-sse-not-a-stream = The response is not an event stream (text/event-stream).
error-sio-refused = The server refused the namespace { $namespace }: { $message }
error-url-invalid = Invalid URL: { $url }
error-proxy-unsupported = This proxy is not supported for this protocol: { $url }
error-proxy-refused = The proxy refused the connection (status { $status }).
error-realtime-message-unknown = This request has no message named “{ $name }”.
error-sio-version = Socket.IO version { $version } is not supported.
error-realtime-session-unknown = This archived session no longer exists.
error-export-format-unknown = Unknown export format: { $format }.
error-realtime-replay-incomplete = This session cannot be replayed: some of its messages are masked or were not kept.
error-automation-action-form = A step action needs exactly one of: message, send, emit, expect, wait, close; only on a real-time connection (step { $step }).
error-automation-connection-missing = Step { $step }: no open connection is named “{ $name }”.
error-realtime-reply-unexpected = The reply does not match what was expected.
error-graphql-ws-refused = The server refused the subscription connection (code { $code }): { $reason }
error-graphql-ws-no-ack = The server did not accept the connection within 10 seconds (no connection_ack).
error-graphql-schema-missing = Response validation needs a schema file (schema).
error-automation-pagination-relay = Step { $step }: relay pagination needs a GraphQL request.
error-codegen-graphql-ws = Generating code is not available for a GraphQL subscription over WebSocket.
error-xml-invalid = The XML cannot be read, line { $line }, column { $column }: { $message }
error-xml-too-large = The XML document is larger than { $max } bytes.
error-xml-too-deep = The XML document has more than { $max } nested levels.
error-xml-dtd-forbidden = DTDs are refused: they can read files and exhaust memory.
error-xml-entity-unknown = Unknown XML entity: { $name }.
error-soap-wsdl-missing = The WSDL { $path } was not found in the collection.
error-soap-wsdl-invalid = { $path } is not a WSDL.
error-soap-operation-missing = The WSDL has no operation “{ $name }” for this service and port.
error-soap-operation-none = Choose a WSDL and an operation first.
error-soap-attachment-too-large = The attachment { $path } is too large to be sent (64 MB at most).
error-soap-envelope-invalid = This text is not a SOAP envelope: security and addressing headers cannot be added.
error-soap-security-material = The WS-Security file { $path } cannot be read: { $message }.
error-soap-security-key-invalid = The WS-Security private key is not a valid PEM RSA key: { $message }.
error-soap-security-certificate-invalid = The WS-Security X.509 certificate is invalid: { $message }.
error-soap-security-sign = The XML-DSig signature could not be produced: { $message }.
error-soap-security-verify = The XML-DSig signature or its digest is invalid: { $message }.
error-soap-security-encrypt = The XML-Enc ciphertext could not be produced: { $message }.
error-soap-security-decrypt = XML-Enc decryption failed: { $message }.
error-soap-security-saml-sign-key = To sign the SAML assertion, add a signature block with a private key and a certificate.
error-soap-not-envelope = A SOAP envelope of the chosen version is expected here.
error-soap-body-missing = The envelope has no Body.
error-soap-element-missing = “{ $expected }” is missing.
error-soap-element-order = “{ $expected }” is expected before this element.
error-soap-element-unexpected = This element is not allowed here.
error-soap-element-unknown = The schema does not define this element.
error-soap-nil = This element cannot be nil, or must be empty when it is.
error-soap-text-unexpected = Text is not allowed here.
error-soap-type-abstract = This type is abstract: choose one of its variants with xsi:type.
error-soap-attribute-missing = The attribute “{ $name }” is missing.
error-soap-attribute-unknown = The schema does not define the attribute “{ $name }”.
error-soap-value-type = “{ $value }” is not a valid { $type }.
error-soap-value-enumeration = “{ $value }” is not one of: { $expected }.
error-soap-value-pattern = “{ $value }” does not match { $expected }.
error-soap-value-length = “{ $value }” does not have the expected length ({ $expected }).
error-soap-value-range = “{ $value }” is outside the limits ({ $expected }).
error-soap-value-digits = “{ $value }” has too many digits ({ $expected }).
error-automation-pagination-soap = Step { $step }: a SOAP request is paged by page, offset or cursor.
error-automation-pagination-element = Step { $step }: the envelope has no element “{ $name }” to receive the page.
error-import-soapui-encrypted = This SoapUI project is encrypted. Save it without a password, then import it again.
error-soap-not-soap = This file is not a SOAP request.
error-grpc-proto-missing = The file { $path } was not found in the collection.
error-grpc-proto-invalid = The .proto file cannot be read: { $message }
error-grpc-service-unknown = The schema has no service “{ $service }”.
error-grpc-method-unknown = The service { $service } has no method “{ $method }”.
error-grpc-message-invalid = The message does not match the schema: { $message }
error-grpc-response-invalid = The reply does not match the schema: { $message }
error-grpc-reflection-failed = The server did not give its schema: { $message }
error-grpc-reflection-unavailable = This server does not offer server reflection: give a .proto file.
error-grpc-reflection-none = Ask the server for its schema first.
error-grpc-not-grpc = The server answered with HTTP status { $status }, not with gRPC.
error-grpc-metadata-invalid = The metadata “{ $name }” is not valid. Its value must be ASCII text, in Base64 if the name ends with -bin.
error-grpc-stream-ended = Sending is over for this call.
error-grpc-schema-write = The schema could not be written to { $path }: { $message }

## MQTT (plan 48)
error-mqtt-refused = The broker refused the connection: { $reason } (code { $code }).
error-mqtt-topic-invalid = The topic “{ $topic }” is not valid here.
error-mqtt-qos-invalid = { $qos } is not a quality of service: 0, 1 or 2.
error-mqtt-broker-invalid = The broker address must start with mqtt://, mqtts://, ws:// or wss://: { $url }
error-mqtt-inflight = Too many messages are waiting for the broker to confirm them.

## MCP (plan 51)
error-mcp-untrusted = Approve this collection to start an MCP server: the file chooses which program runs.
error-mcp-command-missing = Enter the command that starts the MCP server.
error-mcp-spawn = Could not start “{ $command }”: { $message }
error-mcp-exited = The MCP server stopped (code { $code }). Its error output is in the messages.
error-mcp-initialize = The MCP connection could not be set up: { $message }
error-mcp-arguments-invalid = The arguments of the call “{ $name }” are not valid JSON: { $message }
error-mcp-message-invalid = The message must be a JSON object with a “method” key.
error-graphql-type-unknown = The schema has no type “{ $name }”.
error-mcp-arguments = Invalid arguments: { $message }
error-mcp-collection-unknown = Unknown collection “{ $collection }”. Known collections: { $known }.
error-mcp-confirm-refused = The user refused this action.
error-mcp-confirm-unavailable = “{ $tool }” needs the user's approval, and this client cannot ask for it. The user can allow it in the “mcp” section of ufetch.yaml.
error-mcp-connection-limit = At most { $max } connections can be open. Close one first.
error-mcp-connection-unknown = Unknown connection: { $id }
error-mcp-environment-forbidden = Environment “{ $name }” is closed to agents. Allowed environments: { $allowed }.
error-mcp-host-forbidden = An agent's request cannot reach “{ $host }”. Allowed hosts: those of the environments, localhost, and “mcp.allowedHosts” in ufetch.yaml.
error-mcp-language-unknown = Unknown language “{ $language }”. Available: { $known }.
error-mcp-method-forbidden = This environment is read-only for agents: { $method } is refused.
error-mcp-mode = “{ $tool }” needs the “{ $mode }” mode.
error-mcp-not-sendable = { $path } cannot be sent on its own. Use realtime_connect.
error-mcp-override-field = The field “{ $field }” cannot be changed by an agent.
error-mcp-port = Port { $port } cannot be opened: { $message }
error-mcp-program-forbidden = An agent cannot start a local program.
error-mcp-resource-unknown = Unknown resource: { $uri }
error-mcp-run-unknown = Unknown run: { $id }
error-mcp-server-failed = The MCP server failed: { $message }
error-mcp-soap-invalid = The envelope does not match the schema: { $message }
error-mcp-tool-unknown = Unknown tool: { $name }
error-mcp-variable-secret = “{ $name }” is secret: only the user can set it.
error-stomp-refused = STOMP broker refused: { $message }
error-stomp-not-subscribed = No active subscription to “{ $destination }”.
error-stomp-ack-unknown = Message { $message } is not waiting for an acknowledgement.
error-stomp-destination-missing = This message has no STOMP destination.
error-codegen-stomp = No code is generated for a STOMP connection.
error-spec-not-linked = No specification is linked here.
error-spec-not-openapi = { $path } is not an OpenAPI 3 document: only OpenAPI can be synchronized.
error-spec-path = { $path } is not a specification path: use a .yaml or .json file of the collection.
error-contract-spec-missing = No specification is linked to this request (operation { $operation }).
error-contract-operation-missing = Operation “{ $operation }” is not in the linked OpenAPI specification.
error-graphql-schema-invalid = Invalid GraphQL schema: { $message }
error-schedule-cron-invalid = Invalid cron expression: { $field }.
error-schedule-cron-windows-unsupported = This cron expression cannot be expressed as a Windows Task Scheduler trigger.
error-schedule-every-invalid = Invalid interval: { $value }.
error-schedule-os-failed = The operating system scheduler failed: { $command }: { $message }
error-schedule-os-unsupported = The operating system scheduler is not supported on this platform.
error-schedule-unknown = Unknown schedule: { $id }.
error-schedule-needs-when = Give either --cron or --every.
error-mock-rule-invalid = Invalid mock rule in { $path }: { $message }
error-mock-record-failed = Recording against the real API failed: { $message }
error-mock-bind-failed = Cannot listen on { $address }: { $message }
error-mock-graphql-schema = Invalid GraphQL schema: { $message }
error-mock-not-found = No mock route matches this request.
error-mock-example-unknown = No example named “{ $example }”.
error-mock-chaos = Simulated failure (chaos).
error-mock-soap-operation-unknown = No SOAP operation matches the envelope.
error-assistant-disabled = The assistant is disabled. Turn it on in Settings → Assistant.
error-assistant-model-missing = Choose a model in the Assistant settings.
error-assistant-llm-invalid = The model endpoint answered HTTP { $status } without a readable LLM response.
error-assistant-llm-error = The model request failed (HTTP { $status }): { $message }.
error-assistant-arguments = The model gave invalid tool arguments: { $message }.
error-assistant-path-invalid = The assistant cannot propose this path: { $path }.
error-assistant-content-invalid = The assistant proposal has no valid content for { $path }.
error-assistant-write-tool = The assistant never calls a writing tool: use propose_change.
error-assistant-confirm-required = The tool { $tool } needs your confirmation in u-fetch; the assistant cannot call it here.
error-proxy-start-failed = The capture proxy could not start: { $message }
error-proxy-bind-failed = Cannot listen on { $address }: { $message }. Change the port in the settings.
error-proxy-ca-invalid = The certificate authority of the proxy cannot be used: { $message }
error-proxy-ca-store = The certificate store of the system could not be changed: { $message }
error-proxy-capture-unknown = This exchange is no longer in the capture.
error-proxy-request-truncated = The body sent to { $url } is larger than the recorded size: the imported request would be incomplete. Raise the largest size in the settings, then capture again.
error-plugin-permission-invalid = Unknown plugin permission: { $permission }. Expected: network:host, files:folder or env:NAME.
error-plugin-manifest-invalid = This plugin cannot be installed: { $message }
error-plugin-permission-denied = The plugin “{ $plugin }” needs an access that is not granted: { $permission }
error-plugin-load-failed = The plugin “{ $plugin }” cannot be loaded: { $message }
error-plugin-fuel-exhausted = The plugin “{ $plugin }” was stopped: it computes for too long.
error-plugin-memory-limit = The plugin “{ $plugin }” was stopped: it asks for too much memory.
error-plugin-timeout = The plugin “{ $plugin }” was stopped: it does not respond.
error-plugin-failed = The plugin “{ $plugin }” failed: { $message }
error-plugin-invalid-input = The plugin “{ $plugin }” refuses this data: { $message }
error-plugin-access-denied = The plugin “{ $plugin }” tried an access that is not granted: { $message }
error-plugin-not-found = The plugin “{ $plugin }” is not installed.
error-plugin-disabled = The plugin “{ $plugin }” is installed but not active in this collection.
error-plugin-nothing-pending = Choose a plugin to install first.
error-vars-function-invalid = The call “{ $call }” is not written correctly: { $message }
error-load-invalid = Invalid load test: check “{ $field }”.
error-load-scenario-empty = “{ $scenario }” contains nothing to send.
error-load-protocol-unsupported = Load tests do not support this kind of request: “{ $name }”.
error-load-k6-unsupported = This test cannot be written as a k6 script ({ $feature }).
error-load-report-invalid = This file is not a load test report: { $message }
error-load-report-unknown = This load test report no longer exists.
error-load-threads = Cannot start the sending threads: { $message }
error-load-aborted = No response before the end of the test
error-load-other = Other failures
error-load-disconnected = Connection lost
error-load-response-too-large = Response too large to be checked
error-agent-start-failed = Cannot start the agent on port { $port }: { $message }
error-command-unknown = Unknown command: { $name }
error-agent-lost = The agent is no longer connected.
error-browser-unsupported = A browser does not allow “{ $feature }”. Use the local agent (“ufetch serve”) or the desktop app.
error-browser-blocked = The browser blocked the request to { $url }: the server cannot be reached, or it does not allow this page (CORS). The local agent (“ufetch serve”) does not have this limit.
error-browser-redirect = { $url } redirects, and a browser does not show the response of a redirect that is not followed. Use the local agent or the desktop app.
error-browser-header = A browser does not send the “{ $name }” header when opening a WebSocket. Use the local agent or the desktop app.
error-secret-vault-locked = This browser’s secret vault is locked.

# Team relay (plan 67)
error-relay-refused = The relay refused this token. Ask your team for a new link.
error-relay-host-refused = The relay does not allow the host { $host }. Whoever runs it can add it to --allowed-hosts.
error-relay-hosts-missing = A relay needs the list of hosts it may reach: --allowed-hosts api.example.com
error-relay-host-invalid = “{ $host }” is not a host. Expected: api.example.com, *.example.com or host:port.
error-relay-tokens-missing = A relay needs a file of members with their tokens: --tokens members.txt
error-relay-tokens-invalid = Tokens file, line { $line }: { $reason }
error-relay-tokens-unreadable = Cannot read the tokens file { $path }: { $message }
error-relay-lost = The relay { $url } does not answer.
error-path-not-absolute = Write the full path of the folder: { $path } is relative.
error-path-not-found = The folder { $path } does not exist.
error-path-secret = { $path } holds a private key: it is never copied into a collection.
error-path-unknown = The system does not give the location of { $path }. Use “Browse”, or write its path.
error-path-too-large = { $path } is too large to be dropped here (32 MB at most). Use “Browse”, or copy it into the collection folder.
error-settings-host-missing = Write a host.
error-settings-host-invalid = “{ $value }” is not a host. Write only its name, without https:// or path.
error-settings-address-invalid = “{ $value }” is not an IP address, for example 10.0.0.5.
error-settings-header-invalid = “{ $value }” is not a header name: letters, digits and dashes, without spaces.
error-settings-file-missing = Choose a file.
error-settings-list-invalid = Invalid JSON list.
error-response-too-large-to-copy = This response is too large for the clipboard (32 MB at most). Save it instead.
error-note-empty = A note needs some text.
error-page-address-local = Refused: a public page may not reach { $url }, which is an address of this computer or of the local network.
error-page-host-unknown = No address was found for { $host }.
error-page-redirects = Too many redirects.
error-page-timeout = The time allowed for the preview ran out.
error-page-too-large = Larger than { $max } MB.
error-page-status = The server answered { $status }.
error-page-wrong-type = The server answered with another content: { $type }.
error-page-unreadable = This page cannot be read.
error-git-sign-in-needed = The server did not let git in: no key or account was accepted. Try again to answer its questions. { $message }
error-git-host-changed = The key of this server is no longer the one you accepted. Another server may be posing as it, so nothing was sent. Ask its administrator. If the change is expected, remove the old key with “ssh-keygen -R”, then try again. { $message }
error-http-interrupted = The connection was lost before the end of the response.
error-http-resume-refused = The server refused to send the rest (status { $status }). What was received is kept.
error-response-gone = This response is no longer kept: send the request again.
error-response-incomplete = The response is incomplete: neither scripts nor tests were run.
error-response-saved-unread = The response was written straight to a file: scripts and tests ran without its body.
error-response-too-large = The response is larger than 32 MB: scripts and tests ran without its body.
error-desktop-only = This item is sent from the desktop app only.
error-desktop-only-auth = The authentication “{ $type }” is only in the desktop app: the request is not sent without it.
error-feedback-unreachable = The feedback server cannot be reached. Your text is kept: send it again later.
error-feedback-wait = Too many feedbacks sent from here. Your text is kept: try again in { $minutes } min.
error-feedback-already-received = This text has already been received.
error-feedback-email = This email address is not valid.
error-feedback-refused = The server refused this feedback ({ $reason }). Your text is kept.
