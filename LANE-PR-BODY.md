# SolidCat on the web: the first hover, selection, section, and body no longer stop the picture

In the browser, the first time you moved the pointer over a part, selected something, opened a section view, or made the first body in an empty design, the picture stood still for about a quarter of a second. After that it was smooth.

**What changes for you**

- Once nothing has happened for 0.4 s in an open design, the app gets ready what those first gestures need, one small piece a frame. Moving the pointer, pressing a key, or moving the view stops it at once; it goes on when the view is still again.
- If you're quicker than it is, the gesture makes what it needs, as before. Nothing is made twice.
- On large parts and point clouds, the lookup that finds what's under the pointer is no longer built whole while you move. Until it's ready, a part is searched directly, and a very large part or cloud answers as soon as the pointer rests.
- The first section view of a large part doesn't wait for its lookup either; the cut looks the same.
- The first edge you point at on a large part lights at once. Its line may look slightly different until the view has been still for a moment, and then it's drawn as before.
- A section through an assembly cuts every copy of a part on one shared mesh, so opening it no longer copies the mesh for each placement.
- A body you show again, or a design you open again from the start page, gets its lookups too.

**What stays the same**

- The desktop app and SolidCraft's own web version look and act as before. Views now share one set of ground shadow pipelines instead of making one each.
- On a computer without a graphics card (a software renderer), the drawing programs still wait for their first use, because each takes seconds there.

**For whoever builds a release:** the script that lists the WebGL programs to link ahead now also records the ones made while the view is still, so it takes a few minutes instead of about one.

**What can still pause**

- The first time you point at an edge of a placed copy, that one copy's mesh is still moved into place in that frame.
- Faded bodies, glass, and finished materials still make their drawing programs when they're first shown.

Not built, not run, and not measured yet. The tests are written but haven't been run.
