#!/usr/bin/env python3
"""Fails when a packaged shader assigns through a swizzle, or names something with a word WGSL keeps for itself (the host's compiler
refuses it: "name `target` is a reserved keyword"). The list is WGSL's keywords and reserved words."""
import re, sys

WORDS = set("""
alias break case const const_assert continue continuing default diagnostic discard else enable false fn for
if let loop override requires return struct switch true var while
NULL Self abstract active alignas alignof as asm asm_fragment async attribute auto await become cast catch
class co_await co_return co_yield coherent column_major common compile compile_fragment concept const_cast
consteval constexpr constinit crate debugger decltype delete demote demote_to_helper do dynamic_cast enum
explicit export extends extern external fallthrough filter final finally friend from fxgroup get goto
groupshared highp impl implements import inline instanceof interface layout lowp macro macro_rules match
mediump meta mod module move mut mutable namespace new nil noexcept noinline nointerpolation non_coherent
noncoherent noperspective null nullptr of operator package packoffset partition pass patch pixelfragment
precise precision premerge priv protected pub public readonly ref regardless register reinterpret_cast
require resource restrict self set shared sizeof smooth snorm static static_assert static_cast std
subroutine super target template this thread_local throw trait try type typedef typeid typename typeof
union unless unorm unsafe unsized use using varying virtual volatile wgsl where with writeonly yield
""".split())

bad = 0
for path in sys.argv[1:]:
    for n, line in enumerate(open(path, encoding="utf-8"), 1):
        code = line.split("//", 1)[0]
        for m in re.finditer(r"\b(?:let|var|const|fn|struct|override|alias)\s+([A-Za-z_]\w*)|\(\s*([A-Za-z_]\w*)\s*:|,\s*([A-Za-z_]\w*)\s*:", code):
            name = next(g for g in m.groups() if g)
            if name in WORDS:
                print(f"{path}:{n}: `{name}` is a reserved word in WGSL")
                bad += 1
        # WGSL cannot assign through a multi-component swizzle (`v.zw = ...`, `v.xy += ...`): the host
        # refuses the whole shader with "invalid left-hand side of assignment".
        for m in re.finditer(r"\.[xyzwrgba]{2,4}\s*[-+*/]?=(?!=)", code):
            print(f"{path}:{n}: swizzle assignment `{m.group(0).strip()}`: write the whole vector instead")
            bad += 1
sys.exit(1 if bad else 0)
