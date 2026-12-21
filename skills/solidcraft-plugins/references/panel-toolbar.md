# Panel toolbar buttons

Declare docked panels through `runtime.ui` and return the same declarations from the
component's describe export. Both a `button` and each `toolbar` item may set `enabled` to
`true`, `false`, or a panel-data binding such as `{"bind": "/picked"}`. Omission keeps
existing buttons enabled. A binding enables the button only when its value is boolean
`true`; anything else disables it. Disabled buttons use
the host's disabled style and clicks run no entry. Set `/picked` with `ui.set-data` using
`flag(true)` or `flag(false)` as the selection changes. Set `min_host_version` to a host
that supports the field; older hosts refuse it. For typed declarations, use the current WIT's
`panel-plugin-v2` or `panel-dialog-plugin-v2` world. These add `ui-v2` and `ui-provider-v2`
within `craft:plugin@0.2`, preserving the original panel worlds and their compiled plugins.
Return matching declarations from `ui-provider-v2.describe`; its `enabled` field is an
`option<bindable-bool>` with `literal(bool)` and `bind(string)` cases.

