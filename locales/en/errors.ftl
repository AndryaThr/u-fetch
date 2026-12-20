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
error-window-open-failed = Cannot open a new window: { $reason }
