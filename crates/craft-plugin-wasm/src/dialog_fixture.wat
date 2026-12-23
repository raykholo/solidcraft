;; Original hook fixture. Computes/looks up a bounded reply at 8192.
(component
  (type $ty-__PACKAGE__/types@__VERSION__ (;0;)
    (instance
      (type (;0;) string)
      (export (;1;) "json" (type (eq 0)))
      (type $command-failure (record (field "command" string) (field "reason" string)))
      (export "command-failure" (type $command-failure-export (eq $command-failure)))
      (type $field-failure (record (field "field" string) (field "reason" string)))
      (export "field-failure" (type $field-failure-export (eq $field-failure)))
      (type $plugin-error (variant (case "permission-denied" string) (case "command-failed" $command-failure-export) (case "limit-exceeded" string) (case "invalid-manifest" $field-failure-export) (case "invalid-input" $field-failure-export) (case "trap" string) (case "cancelled") (case "unsupported" string)))
      (export "plugin-error" (type (eq $plugin-error)))
    )
  )
  (import "__PACKAGE__/types@__VERSION__" (instance $__PACKAGE__/types@__VERSION__ (;0;) (type $ty-__PACKAGE__/types@__VERSION__)))
  (alias export $__PACKAGE__/types@__VERSION__ "json" (type $json (;1;)))
  (alias export $__PACKAGE__/types@__VERSION__ "plugin-error" (type $plugin-error (;2;)))
  (type $ty-__PACKAGE__/commands@__VERSION__ (;3;)
    (instance
      (alias outer 1 $json (type (;0;)))
      (export (;1;) "json" (type (eq 0)))
      (alias outer 1 $plugin-error (type (;2;)))
      (export (;3;) "plugin-error" (type (eq 2)))
      (type (;4;) (result 1 (error 3)))
      (type (;5;) (func (param "command" string) (param "args" 1) (result 4)))
      (export (;0;) "run" (func (type 5)))
    )
  )
  (import "__PACKAGE__/commands@__VERSION__" (instance $__PACKAGE__/commands@__VERSION__ (;1;) (type $ty-__PACKAGE__/commands@__VERSION__)))
  (core module $main (;0;)
    (type (;0;) (func (param i32 i32 i32 i32 i32)))
    (type (;1;) (func (param i32 i32 i32 i32) (result i32)))
    (type (;2;) (func))
    (import "__PACKAGE__/commands@__VERSION__" "run" (func $run (;0;) (type 0)))
    (memory (;0;) 1)
    (table 1 funcref)
    (global $heap (;0;) (mut i32) i32.const 4096)
    (export "memory" (memory 0))
    (export "cabi_realloc" (func $realloc))
    (export "__PACKAGE__/entry@__VERSION__#execute" (func $execute))
    (func $realloc (;1;) (type 1) (param i32 i32 i32 i32) (result i32)
      (local $at i32)
      global.get $heap
      local.tee $at
      local.get 3
      i32.add
      i32.const 7
      i32.add
      i32.const -8
      i32.and
      global.set $heap
      local.get $at
    )
    (func $box (;2;) (type 2)
      i32.const 512
      i32.const 9
      i32.const 1024
      i32.const 33
      i32.const 0
      call $run
    )
    (export "update-fields" (func $update))
    (func $update (param i32 i32 i32 i32) (result i32)
      __HOOK_CODE__
      i32.const 0 i32.const 0 i32.store
      i32.const 4 i32.const 8192 i32.store
      i32.const 8 i32.const __REPLY_LEN__ i32.store
      i32.const 0)
    (data (i32.const 8192) "__REPLY__")
    (func $execute (;3;) (type 1) (param i32 i32 i32 i32) (result i32)
      i32.const 0 i32.const 0 i32.store
      i32.const 4 local.get 2 i32.store
      i32.const 8 local.get 3 i32.store
      i32.const 0
    )
    (data (;0;) (i32.const 512) "app.write")
    (data (;1;) (i32.const 1024) "{\22length\22:2,\22width\22:3,\22height\22:4}")
    (data (;2;) (i32.const 2048) "app.blocked")
    (@producers
      (processed-by "wit-component" "0.254.0")
    )
  )
  (core module $wit-component-shim-module (;1;)
    (type (;0;) (func (param i32 i32 i32 i32 i32)))
    (table (;0;) 1 1 funcref)
    (export "0" (func 0))
    (export "$imports" (table 0))
    (func (;0;) (type 0) (param i32 i32 i32 i32 i32)
      local.get 0
      local.get 1
      local.get 2
      local.get 3
      local.get 4
      i32.const 0
      call_indirect (type 0)
    )
    (@producers
      (processed-by "wit-component" "0.254.0")
    )
  )
  (core module $wit-component-fixup (;2;)
    (type (;0;) (func (param i32 i32 i32 i32 i32)))
    (import "" "0" (func (;0;) (type 0)))
    (import "" "$imports" (table (;0;) 1 1 funcref))
    (elem (;0;) (i32.const 0) func 0)
    (@producers
      (processed-by "wit-component" "0.254.0")
    )
  )
  (core instance $wit-component-shim-instance (;0;) (instantiate $wit-component-shim-module))
  (alias export $__PACKAGE__/types@__VERSION__ "json" (type $"#type4 json" (@name "json") (;4;)))
  (alias export $__PACKAGE__/types@__VERSION__ "plugin-error" (type $"#type5 plugin-error" (@name "plugin-error") (;5;)))
  (alias core export $wit-component-shim-instance "0" (core func $indirect-__PACKAGE__/commands@__VERSION__-run (;0;)))
  (core instance $__PACKAGE__/commands@__VERSION__ (;1;)
    (export "run" (func $indirect-__PACKAGE__/commands@__VERSION__-run))
  )
  (core instance $main (;2;) (instantiate $main
      (with "__PACKAGE__/commands@__VERSION__" (instance $__PACKAGE__/commands@__VERSION__))
    )
  )
  (alias core export $main "memory" (core memory $memory (;0;)))
  (alias core export $wit-component-shim-instance "$imports" (core table $"shim table" (;0;)))
  (alias export $__PACKAGE__/commands@__VERSION__ "run" (func $run (;0;)))
  (alias core export $main "cabi_realloc" (core func $realloc (;1;)))
  (core func $"#core-func2 indirect-__PACKAGE__/commands@__VERSION__-run" (@name "indirect-__PACKAGE__/commands@__VERSION__-run") (;2;) (canon lower (func $run) (memory $memory) (realloc $realloc) string-encoding=utf8))
  (core instance $fixup-args (;3;)
    (export "$imports" (table $"shim table"))
    (export "0" (func $"#core-func2 indirect-__PACKAGE__/commands@__VERSION__-run"))
  )
  (core instance $fixup (;4;) (instantiate $wit-component-fixup
      (with "" (instance $fixup-args))
    )
  )
  (type (;6;) (result $"#type4 json" (error $"#type5 plugin-error")))
  (type (;7;) (func (param "entry" string) (param "params" $"#type4 json") (result 6)))
  (alias core export $main "__PACKAGE__/entry@__VERSION__#execute" (core func $__PACKAGE__/entry@__VERSION__#execute (;3;)))
  (func $execute (;1;) (type 7) (canon lift (core func $__PACKAGE__/entry@__VERSION__#execute) (memory $memory) (realloc $realloc) string-encoding=utf8))
  ;; Export through a shim component, as wit-component does: a plain instance re-exports the imported
  ;; types under their own identity, which WIT (and so the browser's transpiler) cannot describe.
  (alias export $__PACKAGE__/types@__VERSION__ "command-failure" (type $shim-command-failure))
  (alias export $__PACKAGE__/types@__VERSION__ "field-failure" (type $shim-field-failure))
  (component $command-shim
    (type $def-json string)
    (import "import-type-json" (type $import-json (eq $def-json)))
    (type $def-command-failure (record (field "command" string) (field "reason" string)))
    (import "import-type-command-failure" (type $import-command-failure (eq $def-command-failure)))
    (type $def-field-failure (record (field "field" string) (field "reason" string)))
    (import "import-type-field-failure" (type $import-field-failure (eq $def-field-failure)))
    (type $def-plugin-error (variant (case "permission-denied" string) (case "command-failed" $import-command-failure) (case "limit-exceeded" string) (case "invalid-manifest" $import-field-failure) (case "invalid-input" $import-field-failure) (case "trap" string) (case "cancelled") (case "unsupported" string)))
    (import "import-type-plugin-error" (type $import-plugin-error (eq $def-plugin-error)))
    (import "import-func-execute" (func $import-execute (param "entry" string) (param "params" $import-json) (result (result $import-json (error $import-plugin-error)))))
    (export $export-json "json" (type $import-json))
    (export $export-plugin-error "plugin-error" (type $import-plugin-error))
    (export "execute" (func $import-execute) (func (param "entry" string) (param "params" $export-json) (result (result $export-json (error $export-plugin-error))))))
  (instance $command (instantiate $command-shim
    (with "import-type-json" (type $json))
    (with "import-type-command-failure" (type $shim-command-failure))
    (with "import-type-field-failure" (type $shim-field-failure))
    (with "import-type-plugin-error" (type $plugin-error))
    (with "import-func-execute" (func $execute))))
  (export "__PACKAGE__/entry@__VERSION__" (instance $command))
  (type $update-type (func (param "entry" string) (param "values" $json) (result 6)))
  (alias core export $main "update-fields" (core func $update))
  (func $update (type $update-type) (canon lift (core func $update) (memory $memory) (realloc $realloc) string-encoding=utf8))
  (component $dialog-shim
    (type $def-json string)
    (import "import-type-json" (type $import-json (eq $def-json)))
    (type $def-command-failure (record (field "command" string) (field "reason" string)))
    (import "import-type-command-failure" (type $import-command-failure (eq $def-command-failure)))
    (type $def-field-failure (record (field "field" string) (field "reason" string)))
    (import "import-type-field-failure" (type $import-field-failure (eq $def-field-failure)))
    (type $def-plugin-error (variant (case "permission-denied" string) (case "command-failed" $import-command-failure) (case "limit-exceeded" string) (case "invalid-manifest" $import-field-failure) (case "invalid-input" $import-field-failure) (case "trap" string) (case "cancelled") (case "unsupported" string)))
    (import "import-type-plugin-error" (type $import-plugin-error (eq $def-plugin-error)))
    (import "import-func-update-fields" (func $import-update-fields (param "entry" string) (param "values" $import-json) (result (result $import-json (error $import-plugin-error)))))
    (export $export-json "json" (type $import-json))
    (export $export-plugin-error "plugin-error" (type $import-plugin-error))
    (export "update-fields" (func $import-update-fields) (func (param "entry" string) (param "values" $export-json) (result (result $export-json (error $export-plugin-error))))))
  (instance $dialog (instantiate $dialog-shim
    (with "import-type-json" (type $json))
    (with "import-type-command-failure" (type $shim-command-failure))
    (with "import-type-field-failure" (type $shim-field-failure))
    (with "import-type-plugin-error" (type $plugin-error))
    (with "import-func-update-fields" (func $update))))
  (export "__PACKAGE__/dialog-provider@__VERSION__" (instance $dialog))
)
