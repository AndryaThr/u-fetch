## Automations (plan 31)
tree-new-automation = New automation
tree-new-automation-name = New automation
tab-automation = Automation
automation-missing = This automation no longer exists.
automation-steps = Steps
automation-step = Step
automation-steps-empty = No steps yet. Drag requests here from the tree, or use the + button.
automation-steps-resize = Resize step list
automation-run-resize = Resize run pane
automation-add = Add a step
automation-add-request = Add a request from the collection
automation-add-http = Add a new HTTP request
automation-settings = Inputs and defaults
automation-step-actions = Actions for step { $step }
automation-remove = Remove step
automation-run-from = Run from this step
automation-start = Run
automation-start-shortcut = Run (Ctrl+Enter)
automation-step-by-step = Step by step
automation-next = Next step
automation-pause = Pause
automation-resume = Resume
automation-stop = Stop
automation-step-id = Step ID, used in references
automation-step-shared = Uses “{ $name }” from the collection
automation-step-changed = Uses “{ $name }” with changes for this step
automation-step-own = Request kept in this automation
automation-override-reset = Discard changes
automation-detach = Detach
automation-detach-hint = Copy the request into this automation, so that it no longer follows the collection
automation-attach = Add to collection
automation-attach-hint = Save this request in the collection and use it from there
automation-tab-extract = Extract
automation-tab-timing = Timing
automation-tab-errors = Errors
automation-extract = Values to extract
automation-extract-hint = Later steps read them with {"{{"}steps.{ $step }.name{"}}"}.
automation-extract-from = From
automation-extract-pattern = Path, name or pattern
automation-extract-default = Default
automation-extract-secret = Secret
automation-extract-save = To environment
automation-extract-add = Extract { $name }
automation-from-body = Body (JSONPath)
automation-from-xpath = Body (XPath)
automation-from-header = Header
automation-from-cookie = Cookie
automation-from-status = Status
automation-from-regex = Regular expression
automation-from-script = Script
automation-with = Variables for this step
automation-with-hint = They replace collection and environment variables, for this step only.
automation-none = None
automation-delay = Delay before the next request (ms, or min-max)
automation-delay-before = Extra delay before this step (ms)
automation-timeout = Request timeout (ms)
automation-connect-timeout = Connection timeout (ms)
automation-rate-requests = Rate limit: requests
automation-rate-seconds = Rate limit: per how many seconds
automation-max-duration = Maximum total duration (ms)
automation-on-error = If the step fails
automation-on-error-default = Default ({ $value })
automation-on-error-stop = Stop
automation-on-error-continue = Continue
automation-if = Run only if
automation-expect = Expected statuses
automation-expect-any = Any
automation-retry = Retries
automation-retry-max = Maximum retries
automation-retry-backoff = Wait before retrying (ms)
automation-retry-factor = Multiply the wait by
automation-retry-status = Retry on statuses
automation-retry-timeout = Retry after a timeout
automation-reauth = Sign in again
automation-reauth-hint = If the server refuses the request, run the sign-in step again, then resend the request once.
automation-reauth-step = Sign-in step
automation-reauth-status = On statuses
automation-inputs = Inputs
automation-inputs-hint = Values asked before each run. Steps read them with {"{{"}inputs.name{"}}"}.
automation-defaults = Defaults for all steps
automation-run = Run
automation-timeline = Timeline
automation-response = Response
automation-response-hint = Choose a value to extract it.
automation-response-empty = Run the automation, then choose a step to see its response.
automation-run-empty = Not run yet.
automation-past = Runs
automation-past-pick = Choose a run
automation-state = Result
automation-status = Status
automation-duration = Duration
automation-previous = Previous run
automation-values = Values and errors
automation-state-passed = Passed
automation-state-failed = Failed
automation-state-timeout = Timed out
automation-state-skipped = Skipped
automation-state-cancelled = Stopped
automation-outcome-passed = Completed in { $duration }
automation-outcome-failed = Failed after { $duration }
automation-outcome-stopped = Stopped after { $duration }
automation-outcome-expired = Maximum duration reached after { $duration }
automation-rerun = Signed in again
automation-attempts = { $count } attempts
automation-delta = { $value } ms
automation-ms = { $value } ms
automation-seconds = { $value } s
automation-paused = Paused
automation-sending = Sending…
automation-waiting-delay = Starts in { $seconds } s
automation-waiting-retry = Retries in { $seconds } s
automation-waiting-rateLimit = Rate limit: { $seconds } s

## Loops and groups (plan 32)
automation-add-group = Add a group
automation-group = Group
automation-group-count = { $count ->
    [one] Group of one step
   *[other] Group of { $count } steps
}
automation-group-empty = Empty group. Drag requests here.
automation-group-enter = Move into the group above
automation-group-leave = Move out of the group
automation-tab-loop = Loop
automation-loop-mode = Repeat
automation-loop-none = No
automation-loop-forEach = For each item of a list
automation-loop-times = A number of times
automation-loop-while = While
automation-loop-until = Until
automation-loop-source = List
automation-loop-source-expression = Expression
automation-loop-source-list = Values
automation-loop-source-file = CSV or JSON file
automation-loop-expression = List expression
automation-loop-list = Values, separated by commas
automation-loop-file = File path in the collection
automation-loop-as = Item name
automation-loop-count = Number of times
automation-loop-condition = Condition
automation-loop-max = Maximum iterations
automation-loop-delay = Delay between iterations (ms, or min-max)
automation-loop-break = Stop the loop if
automation-loop-on-error = If an iteration fails
automation-loop-on-error-stop = Stop the loop
automation-loop-on-error-skip = Go to the next one
automation-loop-on-error-retry = Run it once more
automation-loop-collect = Items to collect (JSONPath)
automation-loop-collect-hint = Later steps read the items with {"{{"}steps.{ $step }.collected{"}}"}.
automation-loop-variables = Inside the loop: { $names }.
automation-iteration = Iteration { $index }
automation-iteration-of = Iteration { $index } of { $count }
automation-iterations = { $count ->
    [one] { $count } iteration
   *[other] { $count } iterations
}
automation-iterations-failed = { $count } failed
automation-collected = { $count ->
    [one] { $count } item
   *[other] { $count } items
}
automation-timeline-hidden = { $count } older results are not shown.
automation-timeline-more = Show more

## Pagination and files (plan 33)
automation-tab-collect = Pages and files
automation-paginate = Pagination
automation-paginate-page = Page number
automation-paginate-offset = Offset
automation-paginate-cursor = Cursor
automation-paginate-link-header = Link header
automation-paginate-next-url = Next page address in the response
automation-paginate-param = Parameter
automation-paginate-start = First value
automation-paginate-step = Step size
automation-paginate-limit = Items per page
automation-paginate-limitParam = Items per page parameter
automation-paginate-next-cursor = Next cursor (JSONPath)
automation-paginate-next-next-url = Next address (JSONPath)
automation-paginate-custom = The next page is read by a “{ $from }” extractor. Edit it in the file.
automation-paginate-stopWhen = Stop after a page if
automation-paginate-maxPages = Maximum number of pages
automation-paginate-end-page = Stops at the first page that is empty, or shorter than the number of items per page.
automation-paginate-end-offset = Stops at the first page shorter than the number of items per page.
automation-paginate-end-cursor = Stops when the response has no more cursor.
automation-paginate-end-link-header = Stops when the response has no link to a next page.
automation-paginate-end-next-url = Stops when the response has no next address.
automation-page = Page { $index }
automation-pages = { $count ->
    [one] { $count } page
   *[other] { $count } pages
}
automation-outputs = Files
automation-outputs-hint = Written when the automation ends.
automation-outputs-step-hint = Written every time the step ends.
automation-output-add = Add a file
automation-output-new = New file
automation-output-remove = Remove this file
automation-output-from = Content
automation-output-file = File, in the collection or full path
automation-output-format = Format
automation-output-format-pick = Choose a format
automation-output-format-json = JSON
automation-output-format-jsonl = JSON Lines
automation-output-format-csv = CSV
automation-output-format-raw = As received
automation-output-mode = If the file exists
automation-output-mode-overwrite = Replace it
automation-output-mode-append = Add to the end
automation-output-mode-timestamped = Create another one, dated
automation-output-columns = Columns (all if empty)
automation-output-separator = Separator
automation-output-tab = Tab
automation-output-header = Write the column names
automation-output-per-page = One file per page
automation-output-secrets = Write secret values in clear text
automation-output-tracked = This file would be added to the git repository.
automation-output-ignore = Ignore it
automation-output-written = { $count ->
    [one] { $count } item
   *[other] { $count } items
} · { $size } KB
automation-outputs-hidden = { $count ->
    [one] { $count } more file
   *[other] { $count } more files
}
automation-resume-page = Resume at page { $page }
automation-resume-hint = The “{ $step }” step was interrupted. Earlier steps run again, then its files are completed.
automation-connection = Connection
automation-tab-actions = Actions
automation-connection-hint = A named connection stays open for the next steps, which take it back by the same name.
automation-actions-hint = One key per action: message, send, emit, expect, wait or close.
automation-actions-invalid = The JSON is incomplete, or has a key other than ws, sse, sio, override and actions.
automation-add-session = Real-time connection
