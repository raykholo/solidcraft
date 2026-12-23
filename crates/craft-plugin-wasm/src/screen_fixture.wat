;; A live screen (`screen-plugin`): `start` succeeds, and each `tick` returns a 2x2 frame whose first
;; pixel is (number of inputs, low byte of now-ms, ticks so far, 255). The instance keeps its count
;; between ticks. __TICK__ runs at the top of tick (a test puts a loop there).
(component
  (import "craft:plugin/types@0.2.0" (instance $types
    (type $c (record (field "command" string) (field "reason" string)))
    (export "command-failure" (type $cf (eq $c)))
    (type $f (record (field "field" string) (field "reason" string)))
    (export "field-failure" (type $ff (eq $f)))
    (type $e (variant
      (case "permission-denied" string) (case "command-failed" $cf)
      (case "limit-exceeded" string) (case "invalid-manifest" $ff)
      (case "invalid-input" $ff) (case "trap" string) (case "cancelled") (case "unsupported" string)))
    (export "plugin-error" (type $error (eq $e)))))
  (alias export $types "plugin-error" (type $error))
  (import "craft:plugin/source@0.2.0" (instance $source
    (type $fi (record (field "name" string) (field "size" u64)))
    (export "file-info" (type $file-info (eq $fi)))))
  (alias export $source "file-info" (type $file-info))
  (core module $main
    (memory (export "memory") 2)
    (global $heap (mut i32) (i32.const 65536))
    (global $ticks (mut i32) (i32.const 0))
    (func (export "realloc") (param i32 i32 i32 i32) (result i32)
      (local $at i32)
      global.get $heap local.tee $at local.get 3 i32.add i32.const 7 i32.add i32.const -8 i32.and global.set $heap local.get $at)
    ;; start(option<file-info>) -> result<_, plugin-error>: ok.
    (func (export "start") (param i32 i32 i32 i64) (result i32)
      i32.const 0 i32.const 0 i32.store8
      i32.const 0)
    ;; tick(now-ms, list<input>) -> result<option<frame>, plugin-error>.
    (func (export "tick") (param $now i64) (param $inputs i32) (param $count i32) (result i32)
      __TICK__
      global.get $ticks i32.const 1 i32.add global.set $ticks
      ;; The frame's pixels at 4096.
      i32.const 4096 local.get $count i32.store8
      i32.const 4097 local.get $now i32.wrap_i64 i32.store8
      i32.const 4098 global.get $ticks i32.store8
      i32.const 4099 i32.const 255 i32.store8
      ;; The reply at 256: ok, some, 2 x 2, the 16 bytes at 4096.
      i32.const 256 i32.const 0 i32.store8
      i32.const 260 i32.const 1 i32.store8
      i32.const 264 i32.const 2 i32.store
      i32.const 268 i32.const 2 i32.store
      i32.const 272 i32.const 4096 i32.store
      i32.const 276 i32.const 16 i32.store
      i32.const 256))
  (core instance $main (instantiate $main))
  (alias core export $main "memory" (core memory $memory))
  (alias core export $main "realloc" (core func $realloc))
  (alias core export $main "start" (core func $start-core))
  (alias core export $main "tick" (core func $tick-core))
  (type $frame (record (field "width" u32) (field "height" u32) (field "rgba" (list u8))))
  (type $motion (record (field "x" float32) (field "y" float32) (field "dx" float32) (field "dy" float32)))
  (type $input (variant
    (case "key-down" string) (case "key-up" string) (case "pointer-move" $motion)
    (case "pointer-down" u8) (case "pointer-up" u8) (case "focus" bool)))
  (type $start-result (result (error $error)))
  (type $start-type (func (param "file" (option $file-info)) (result $start-result)))
  (type $tick-result (result (option $frame) (error $error)))
  (type $tick-type (func (param "now-ms" u64) (param "input" (list $input)) (result $tick-result)))
  (func $start (type $start-type) (canon lift (core func $start-core) (memory $memory) (realloc $realloc)))
  (func $tick (type $tick-type) (canon lift (core func $tick-core) (memory $memory) (realloc $realloc)))
  ;; Export through a shim component, as wit-component does: a plain instance re-exports the imported
  ;; types under their own identity, which WIT (and so the browser's transpiler) cannot describe.
  (alias export $types "command-failure" (type $shim-command-failure))
  (alias export $types "field-failure" (type $shim-field-failure))
  (component $provider-shim
    (type $def-command-failure (record (field "command" string) (field "reason" string)))
    (import "import-type-command-failure" (type $import-command-failure (eq $def-command-failure)))
    (type $def-field-failure (record (field "field" string) (field "reason" string)))
    (import "import-type-field-failure" (type $import-field-failure (eq $def-field-failure)))
    (type $def-plugin-error (variant (case "permission-denied" string) (case "command-failed" $import-command-failure) (case "limit-exceeded" string) (case "invalid-manifest" $import-field-failure) (case "invalid-input" $import-field-failure) (case "trap" string) (case "cancelled") (case "unsupported" string)))
    (import "import-type-plugin-error" (type $import-plugin-error (eq $def-plugin-error)))
    (type $def-file-info (record (field "name" string) (field "size" u64)))
    (import "import-type-file-info" (type $import-file-info (eq $def-file-info)))
    (type $def-frame (record (field "width" u32) (field "height" u32) (field "rgba" (list u8))))
    (import "import-type-frame" (type $import-frame (eq $def-frame)))
    (type $def-pointer-motion (record (field "x" float32) (field "y" float32) (field "dx" float32) (field "dy" float32)))
    (import "import-type-pointer-motion" (type $import-pointer-motion (eq $def-pointer-motion)))
    (type $def-input (variant (case "key-down" string) (case "key-up" string) (case "pointer-move" $import-pointer-motion) (case "pointer-down" u8) (case "pointer-up" u8) (case "focus" bool)))
    (import "import-type-input" (type $import-input (eq $def-input)))
    (import "import-func-start" (func $import-start (param "file" (option $import-file-info)) (result (result (error $import-plugin-error)))))
    (import "import-func-tick" (func $import-tick (param "now-ms" u64) (param "input" (list $import-input)) (result (result (option $import-frame) (error $import-plugin-error)))))
    (export $export-plugin-error "plugin-error" (type $import-plugin-error))
    (export $export-file-info "file-info" (type $import-file-info))
    (export $export-frame "frame" (type $import-frame))
    (export $export-pointer-motion "pointer-motion" (type $import-pointer-motion))
    (type $re-input (variant (case "key-down" string) (case "key-up" string) (case "pointer-move" $export-pointer-motion) (case "pointer-down" u8) (case "pointer-up" u8) (case "focus" bool)))
    (export $export-input "input" (type $import-input) (type (eq $re-input)))
    (export "start" (func $import-start) (func (param "file" (option $export-file-info)) (result (result (error $export-plugin-error)))))
    (export "tick" (func $import-tick) (func (param "now-ms" u64) (param "input" (list $export-input)) (result (result (option $export-frame) (error $export-plugin-error))))))
  (instance $provider (instantiate $provider-shim
    (with "import-type-command-failure" (type $shim-command-failure))
    (with "import-type-field-failure" (type $shim-field-failure))
    (with "import-type-plugin-error" (type $error))
    (with "import-type-file-info" (type $file-info))
    (with "import-type-frame" (type $frame))
    (with "import-type-pointer-motion" (type $motion))
    (with "import-type-input" (type $input))
    (with "import-func-start" (func $start))
    (with "import-func-tick" (func $tick))))
  (export "craft:plugin/screen-provider@0.2.0" (instance $provider))
)
