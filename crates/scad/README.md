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
render is a retained pass-through. Named colors currently produce Unsupported.
Diagnostics retain echo and assertion messages; failed assertions return errors.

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

This first implementation requires further semantic conformance work: matrix arithmetic, full search overloads, named colors, and exact include/use lexical scope
behavior. Module/function registries currently span the evaluation rather than
being nested lexical registries. Forward references between assignments are not
resolved; scope assignment values are evaluated in source order before calls.
Modifier `*` disables a subtree; visual/root modifiers are currently traversed
without retaining their semantics. These gaps must be addressed before treating
the reader as a complete OpenSCAD implementation.

No Cargo commands were run in the authoring environment. Native tests, clippy,
formatting, workspace checks and wasm32 compilation require CI validation.
