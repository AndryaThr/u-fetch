## Specifications (plan 53)
spec-title = Specifications
spec-close = Close
spec-save = Save the specification
spec-none = This collection has no OpenAPI or AsyncAPI file. Import one, or write one from the requests.
spec-create = Create from the collection
spec-missing = { $name }: the linked file { $path } does not exist.
spec-file = File
spec-linked-to = Linked to
spec-unlinked = Not linked
spec-whole-collection = The whole collection
spec-tab-edit = Edit
spec-tab-sync = Synchronize
spec-editor = Text of { $path }
spec-outline = Document outline
spec-outline-filter = Find an operation or a schema
spec-kind-operation = Operations
spec-kind-channel = Channels
spec-kind-message = Messages
spec-kind-schema = Schemas
spec-diagnostics = { $count ->
    [0] No remark.
    [one] { $count } remark
   *[other] { $count } remarks
}
spec-diagnostics-list = Remarks
spec-level-error = Error
spec-level-warning = Warning
spec-level-info = Advice
spec-to-collection = From the specification to the requests
spec-to-collection-hint = Scripts, examples and what you changed here stay. An unticked change will be offered again.
spec-in-sync = The requests follow the specification.
spec-changes = Changes from the specification
spec-deleted-here = This request was deleted here.
spec-kept = Changed on both sides: the value from here stays.
spec-apply = { $count ->
    [one] Apply { $count } change
   *[other] Apply { $count } changes
}
spec-applied = Added: { $added }, changed: { $modified }, removed: { $removed }.
spec-from-collection = From the requests to the specification
spec-from-collection-hint = Schemas, extensions and operations missing here stay in the file. In YAML, only the comments at the top are kept.
spec-compare = Compare with the specification
spec-up-to-date = The specification already says all of this.
spec-write = Write { $path }
spec-written = { $path } written.
spec-syntax = Syntax: { $message }
spec-not-a-spec = This document has no “openapi” or “asyncapi” version.
spec-version = The structure of { $format } { $version } is not checked.
spec-unknown = “{ $name }” is not a known field here.
spec-required = “{ $name }” is missing.
spec-since = “{ $name }” only exists since version { $version }.
spec-type = { $expected ->
    [string] A text is expected.
    [boolean] True or false is expected.
    [list] A list is expected.
   *[object] An object is expected.
}
spec-enum = Allowed values: { $allowed }.
spec-path-slash = The path “{ $path }” must start with “/”.
spec-status = “{ $status }” is not a status code.
spec-ref-missing = { $ref } points to nothing.
spec-operation-id = { $name } has no operationId.
spec-operation-id-unique = The operationId “{ $id }” is used twice.
spec-operation-description = { $name } has neither a summary nor a description.
spec-operation-success = { $name } describes no successful response.
spec-operation-tag = The tag “{ $tag }” is not declared in “tags”.
spec-parameter-description = The parameter “{ $name }” has no description.
spec-path-parameters = “{ $name }” must be both in the path { $path } and among its parameters.
spec-path-duplicate = { $path } describes the same path as another one.
spec-info-description = The document has no description.
spec-message-payload = This message has neither a payload nor an example.
spec-unused-component = “{ $name }” is not used.
