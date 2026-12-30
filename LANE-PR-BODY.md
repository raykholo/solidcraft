## Change

Shelling a block with a round post that stands a hair out of its side works again.

If a post stood 1 or 2 millionths of a millimetre out of a flat side, under an open sloping top, Shell could be refused. Whether it was depended on the wall. SolidCraft 0.75.0 built two of these walls that main refuses.

**What was wrong.** A post that barely stands out of a side crosses it in two lines very close together, on either side of the line where it touches. When the block and the post were joined, the two were read as one, so the part's corner landed on one of them, about 0.016 mm from the touching point. In the hollow the post is smaller, so its two lines lie closer together, and the edges at that corner no longer end at one point. Depending on the wall, Shell then said that an edge of the offset closes to nothing, or that the body built is not a manifold solid.

**What it does now.** After either refusal, Shell tries once more with a copy of the part whose corner is at the touching point, where it is when the post is flush. No surface moves. If the post's own seam ends at that corner, the seam is turned to the far side of the post first, and it stays there in the result.

The new result is kept only if it is a closed solid, no hollow is lost, and the wall is nowhere thinner than asked. Where the post stands on the open face, its own wall is checked above that face only: under a sloping opening the hollow comes nearer to the foot of the post, and it does so with a flush post too. A shell that built before is not touched.

**Expected volumes**, worked out by hand for the reported part (400 x 422.296, post 2 millionths out):

| Wall | Volume |
|---|---|
| 45.0863 | 25177369.354 |
| 32 | 19136083.296 |
| 20 | 12728873.214 |

**Still refused:**
- a part where some edge other than the post's seam also ends at that corner
- a post whose seam, once turned away, would end at a second corner of the same kind, such as a post that just touches two opposite sides
- a part with another fault that Shell can't resolve; it keeps the first message

Fixes #43318

Changes a default: no

## Validation

This version has not been built or run yet. The tests are written, with volumes worked out by hand: the reported part at the three walls, mirrored and turned; six walls from 0.3 to 0.8 of the post's radius; the post's seam at the corner; a level top; the post's own end open instead of the top; and the check of the post's wall by itself.

## Screenshots of the behavior (when observable)

To be added once it is built.
