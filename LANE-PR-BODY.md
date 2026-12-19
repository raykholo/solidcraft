# Let variable fillets follow closed tangent rims

A variable fillet on the split rim of a sphere cut flat previously stopped at the sphere seam. We now carry the radius law over the complete tangent chain and allow a closed chain when its start and end radii agree. A mismatched law is refused with a reason naming the endpoint radii.

We use the same variable section for equal and varying control radii. Closed chains start at the vertex nearest the requested start point, and each edge keeps its share of the joined curve parameter.

Fixes #29649

Results change: yes. Variable fillets on split closed tangent rims can now build instead of refusing an unblended tangent continuation. Equal control radii define the same constant radius by B-spline partition of unity; a peaked law's rolling balls lie between the constant-radius envelopes. A single-edge variable fillet still rounds only the picked edge; the whole tangent chain is rounded through the explicit chain entry point. Closed multi-edge chains with unequal endpoint radii remain invalid and receive an explicit reason. The blend result version is raised for rebuilds.

The square notch in #29651 requires law domains to be carried through sharp corner construction and newly created edges. Its right-angle turns are not a smooth tangent chain, so extending the chain mapper does not supply that construction.

Changes a default: no
