## Request editor (plan 13)
request-loading = Loading the request…
request-missing = This request is no longer in the collection.
request-saving = Saving…
request-saved = Saved
request-save-error = The request could not be saved.
request-method = Method
request-method-choose = Choose a method
request-url = URL
request-url-placeholder = api.example.com/users
request-send = Send
request-send-shortcut = Send (Ctrl+Enter)
request-cancel = Cancel
request-tabs = Request sections
request-tab-params = Params
request-tab-path = Path
request-tab-headers = Headers
request-tab-body = Body
request-tab-auth = Auth
request-tab-settings = Settings
request-tab-docs = Docs
request-docs = Documentation
request-docs-hint = Markdown is supported.
request-split-label = Resize the response pane
request-path-hint = Parameters written as :name in the URL appear here.
request-path-empty = No path parameters. Add :name in the URL to create one.
request-headers-implicit-hint = These headers are computed by the core when the request is sent.
request-header-implicit = Implicit header { $name }
request-header-computed = Computed on send

## Key/value tables
request-kv-enabled-column = Enabled
request-kv-name = Name
request-kv-value = Value
request-kv-description = Description
request-kv-remove-column = Remove
request-kv-enabled = Enable { $name }
request-kv-unnamed = unnamed row
request-kv-remove = Remove row
request-kv-add = Add a row
request-kv-bulk = Bulk edit
request-kv-bulk-hint = One name: value pair per line. A leading # disables the line.
request-kv-empty = Nothing here yet.

## Body
request-body-type = Body type
request-body-none = None
request-body-json = JSON
request-body-xml = XML
request-body-text = Text
request-body-html = HTML
request-body-javascript = JavaScript
request-body-form = Form data
request-body-urlencoded = URL encoded
request-body-binary = Binary file
request-body-none-hint = No body is sent.
request-body-content = Body content
request-body-field-type = Type
request-body-field-text = Text
request-body-field-file = File
request-body-content-type = Content-Type (optional)
request-body-src = File
request-body-src-placeholder = ./collection/path/file.bin
request-body-binary-hint = Path of a file inside the collection, sent as-is.

## Request settings
request-settings-hint = An empty field inherits the collection, folder and default value.
request-tls-unverified = TLS verification is off: the server may be an impostor.
response-tls-unverified = TLS not verified
request-settings-inherit = Inherit
request-settings-yes = Yes
request-settings-no = No

## SOAP
request-soap-version = SOAP version
request-soap-action = SOAP action
request-soap-envelope = SOAP envelope

## Response (plan 13, extended by plan 17)
request-response = Response
request-response-empty = Send the request to see the response.
request-response-sending = Sending…
request-response-streaming = Receiving events…
request-response-cancelled = Request cancelled.
request-response-stage-dns = DNS: { $ms }
request-response-stage-connect = TCP: { $ms }
request-response-stage-tls = TLS: { $ms }
request-response-stage-headers = HTTP { $status } { $version }
request-response-progress = Received { $down }, sent { $up }
request-response-redirects = { $count ->
    [one] { $count } redirect
   *[other] { $count } redirects
}
request-response-loading-body = Loading the body…
request-response-body-error = The body could not be loaded: { $message }
request-response-body-empty = Empty body.
request-response-truncated = Showing { $shown } of { $total }.

## Scripts (plan 26)
request-tab-scripts = Scripts
scripts-pre-request = Pre-request
scripts-post-response = Post-response
scripts-pre-hint = Runs before sending. The request, variables and cookies can be changed.
scripts-post-hint = Runs after the response, with pm.response and pm.test.
scripts-untrusted = Scripts are blocked because this collection has not been approved.
scripts-approve = Approve scripts
scripts-dialect = Script dialect
scripts-convert = Convert to pm
scripts-converted = Script converted to pm.
scripts-convert-left = Convert these by hand:
scripts-convert-line = line { $line }: { $code }
scripts-convert-unread = line { $line }: syntax error, nothing was converted
scripts-blocked = Scripts were skipped: this collection is not approved.
viewer-tab-tests = Tests
viewer-tab-visualizer = Visualization
viewer-tab-console = Console
viewer-tests-empty = The scripts did not run any tests.
viewer-test-pass = PASS
viewer-test-fail = FAIL
viewer-test-skip = SKIP
viewer-test-line = line { $line }
viewer-console-filter = Show
viewer-console-filter-all = All
viewer-console-filter-log = Logs
viewer-console-filter-warn = Warnings
viewer-console-filter-error = Errors
viewer-console-filter-network = Network
viewer-console-search = Filter messages
viewer-console-empty = No messages.
viewer-console-network-ok = { $method } { $url } → HTTP { $code }
viewer-console-network-error = { $method } { $url } — { $error }

## Assertions et snapshots (plan 27)
viewer-json-tree = Response JSON
assertion-menu-label = Generate an assertion
assertion-menu-equal = Equals
assertion-menu-type = Type
assertion-menu-exists = Exists
assertion-menu-regex = Matches regex
assertion-menu-length = Length
assertion-menu-schema = Schema of the whole response
assertion-menu-schema-remove = Stop expecting a schema
snapshot-open = Freeze as snapshot
snapshot-name = Snapshot name
snapshot-ignore = Ignored JSONPaths (comma-separated)
snapshot-ignore-placeholder = $.timestamp, $..id
snapshot-save = Save snapshot
snapshot-saved = Snapshot saved to { $path }.
request-kv-add-param = Add a parameter
request-kv-add-header = Add a header
request-kv-add-field = Add a field
request-kv-empty-param = This request has no parameters.
request-kv-empty-header = No headers besides the automatic ones.
request-kv-empty-field = This form has no fields.
request-kv-descriptions = Descriptions
request-kv-move = Drag to move, or Alt+↑ and Alt+↓ in the row
request-kv-move-hint = Alt+Up and Alt+Down move the row.
request-kv-move-column = Move
request-headers-implicit-count = Added automatically ({ $count })
request-kv-restore = Undo removal
request-send-more = Other ways to send
request-send-save = Send and save to a file
receive-saving = Saving “{ $name }”…
receive-live = Receiving…
receive-live-text = Text received so far
receive-progress = Progress
receive-progress-of = { $down } of { $total } received.
receive-only = { $down } received.
receive-rate = { $rate }/s
receive-left = { $time } left
receive-large-title = This file is large: nothing more is received without your agreement.
receive-large-hint = The time spent here does not count towards the request timeout. The threshold is in the response settings.
receive-file-name = Name
receive-file-type = Type
receive-file-size = Size
receive-file-place = Location
receive-size-unknown = Not announced by the server ({ $received } already received)
receive-free-space = Free space in the browser
receive-space-short = The browser does not have enough room for this file.
receive-save = Save to a file
receive-anyway = Receive anyway
receive-incomplete = Incomplete response.
receive-stopped = Stopped before the end.
receive-timed-out = The request timed out.
receive-not-resumable = The server does not allow the rest to be requested.
receive-restarted = The server could not send only the rest: everything was received again from the start.
receive-resume = Resume
receive-resume-save = Resume and save
receive-timeout-setting = Change the timeout
receive-saved = Saved to a file
receive-file-save = Save
preview-image-failed = This image cannot be displayed.
preview-pdf-failed = This PDF cannot be displayed.
preview-pdf-locked = This PDF is protected by a password: save it to open it.
preview-pdf-page = Page { $number }
preview-pdf-pages = PDF, { $count -> 
    [one] { $count } page
   *[other] { $count } pages
 }
