# solidcraft-scad

A clean-room, filesystem-free OpenSCAD language reader. This crate uses only std
and serde and has no SolidCraft dependencies. `read(source, limits, resolver)`
returns a document or a source-located error. All examples and tests are original;
no OpenSCAD, Extrudo, BOSL2 or other GPL implementation or library was consulted.
This is an import reader, not an OpenSCAD renderer or exporter.

## IR contract

`ir::Document` is serde serializable. Parameters retain assignment order, name,
source expression text, value and optional customizer ranges, choices and group.
`Value` distinguishes undef, booleans, numbers, strings, lists and function handles.
Function handles are informational identifiers, not executable serialized closures.

The tree retains exact primitive dimensions, 2D profiles, booleans, transforms,
colors, extrusion and projection. Matrices are row-major, act on column vectors,
and store translations in the final column. Angles are degrees. Curved primitives
retain `$fn`, `$fa` and `$fs`, without generating a polygonal approximation.
Pattern stores count, step transform and the first transformed child: instance k
is `step^k * child`. Only affine translation or scalar rotation with equal
children and uniform evaluated transforms qualifies; other loops are expanded.
This implementation detects patterns after bounded expansion.

Unsupported nodes retain their name, explanation and children, accompanied by a
source-located loss. Hull, minkowski, offset, text, surface, import and unknown
modules use this representation. Resize requires bounds and is unsupported;
render is a retained pass-through. SVG/CSS named colors (case insensitive) and
`#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa` produce Color. An explicit alpha
argument overrides embedded alpha. Unknown/invalid names produce a diagnostic
and retain uncolored geometry, without an Unsupported node.
Diagnostics retain echo and assertion messages; failed assertions return errors.

### Argument provenance

Every Node variant adds `sources: BTreeMap<String, ArgSource>` (serde defaults
missing maps to empty); all existing evaluated fields remain. `Node::sources()`
returns this map. Named arguments use their written name; positional built-in
arguments use canonical names (`size`, `r`, `v`, `a`, `m`, `points`, `newsize`,
etc.). Other positional arguments use `arg0`, `arg1`, etc. Omitted defaults and
synthetic grouping nodes have no argument records. Rust enum matches should use
`..` to allow additive metadata fields.

`ArgSource` has `expr: String`, `param_expr: Option<String>`,
`refs: Vec<String>` and `items: Vec<ArgSource>`. `expr` preserves original source
text. `refs` is sorted and unique, naming top-level `params` dependencies through
local bindings, module arguments, let bindings and function calls. Literals have
empty refs. Each top-level parameter is an independent input, even when its
initial value was computed from another parameter.

`param_expr` substitutes local bindings and module arguments, parenthesized,
while preserving top-level parameter names and original spacing. For example:

```scad
module box(w){ cube([w, w/2, 3]); }
width=20;
box(width);
```

The cube's `sources["size"]` has `expr = "[w, w/2, 3]"`,
`param_expr = Some("[(width), (width)/2, 3]")`, `refs = ["width"]`.
`items` contains each vector literal element's own source, recursively (including
polygon/polyhedron point coordinates). `let` bindings are substituted in their
body. Calls are not inlined: supported pure builtin calls retain their syntax; user
function results, loop variables, `$` specials,
unknown names and comprehensions conservatively yield None. Rewriting is capped
at 4096 bytes and 32 nested substitutions/AST levels; exceeding a cap yields None.
Dependency tracking continues through bindings even when rewriting is unavailable.

Transforms retain their individual nodes instead of combining adjacent matrices,
so every translate/rotate/scale/mirror/multmatrix argument keeps its own record.
Resize remains Unsupported, with its arguments still recorded. A Pattern adds
`sources["range"]` for the loop range; its first transformed child's source
retains the loop variable (and therefore has no parameter-only rewrite). For
`for(i=[0:count-1]) translate([i*pitch,0,0]) cube(2);`, range refs are `["count"]`
and the translation refs include `count` and `pitch`. Existing count/step fields
remain evaluated, and the range record permits consumers to track their inputs.

Modifiers `%` and `*` discard their subtrees, `#` retains geometry, and `!`
selects only its subtree, discarding ancestors and siblings. As documented for
multiple root modifiers, only the first encountered active `!` is used (evaluation
order, including module expansion); later roots do not add geometry. Roots within
background/disabled or unselected conditional branches are inactive.

Multiplication supports scalar/matrix, matrix/vector, vector/matrix,
matrix/matrix and vector dot products. Rectangular numeric matrices require
compatible dimensions. Ragged or mismatched operands produce undef plus an
arithmetic diagnostic; arithmetic work counts toward the evaluation step limit.

## Language and limits

The lexer preserves byte spans and one-based Unicode line/column positions.
The parser handles definitions, children, conditionals, loops, comprehensions,
functions, operators and include/use directives. Last assignment in a scope wins;
ordinary module parameters use their definition environment and `$` variables
inherit the caller's environment. No implicit filesystem resolution is provided.

Default limits: 4 MiB per source, 500,000 tokens per source, AST nesting 128,
evaluation recursion 128, one million loop iterations, 100,000 constructed CSG
nodes, one million list elements, 4 MiB strings, five million evaluation steps,
and include depth 32. Include cycles are rejected by resolver path spelling.
The caller should canonicalize aliases and refuse unwanted paths. Limits use
work counters, never clocks, threads or filesystem APIs, and are configurable.

## Current limitations

This implementation requires further semantic conformance work: full search overloads and exact include/use lexical scope
behavior. Module/function registries currently span the evaluation rather than
being nested lexical registries. Forward references between assignments are not
resolved; scope assignment values are evaluated in source order before calls.
These gaps must be addressed before treating
the reader as a complete OpenSCAD implementation.

No Cargo commands were run in the authoring environment. Native tests, clippy,
formatting, workspace checks and wasm32 compilation require CI validation.
