# Sketch projections on exact surfaces

The mesh-decisions list (collaborators#14) identified reference-tessellation-dependent sections and cylinder iso curves.

Plane sections now use the existing `solidcore_ops::sweep::face_section` query by face index, exposed through `crates/kernel-solidcore` as `Body::face_plane_section`. The doc crate sequences these queries and converts the returned record curves to sketch geometry. It no longer sections B-rep display triangles. The existing exact iso-curve implementation was already used for B-reps, but received a mesh-snapped point; its face and point now come from exact trimmed-face queries.

The exact face-under-point capability mentioned as #32818 in the brief is present (`face_within`, `point_lies_on_face`). `Body::point_inside_face`, assigned to #32821 in the brief, is absent, but is unnecessary: the section query accepts a face index directly. No replacement interior-point query was written. PR numbers come from the brief; no GitHub API requests were made.

Deleted mesh-decisions entries:

- `xtask/mesh-decisions/crates/doc/src/project.rs/section_segments.txt`
- `xtask/mesh-decisions/crates/doc/src/project3d.rs/iso_curve.txt`

Their helpers remain for mesh bodies, whose geometry is triangles; the checker exemptions describe that narrowed use.

Deferred entries under `project.rs`: `body_mesh`, `first_hits`, `nearest_face`, `resolve_face_indices`, `resolve_named_edge`, `resolve_named_face`, `resolve_uncached`, `silhouette`. Deferred entries under `project3d.rs`: `part_of`, `spun_outline`, `tris`. Body discovery and other reference resolution still have mesh dependencies, as those entries record.

## Derived expectations

For a cylinder of radius 10 along Z, the section at y = 6 satisfies x² + 36 = 100, hence x = ±8 exactly. Its caps trim z to 0 and 20. The added doc regression supplies reference meshes with chord tolerances 0.5 and 0.01 and rotates their sampling by the orthogonal matrix with rows (0.6, -0.8), (0.8, 0.6). The exact cylinder is unchanged. At angular parameter zero its generator has endpoints (10,0,0) and (10,0,20). The section's exact corners and the iso generator are asserted with equality, and the two iso results are compared bit for bit. Before the change, sectioning facets approximates ±8 and projecting the iso pick onto a chord moves it off (10,0,10); execution against the old implementation remains to be confirmed in CI.

The existing engine generator assertion now requires exactly (6,0,0) and (6,0,20), derived from radius 6 and the cap planes. The tilted radius-5 cylinder with axis (1,0,1)/√2 at z = 10 has section (x−10)²/2 + y² = 25, an ellipse with semiaxes 5√2 and 5; it must produce exact curved geometry rather than a tessellation-dependent set of lines.

## Validation and limitations

Passed: rustfmt on every changed Rust file, rustfmt --check, and git diff --check. No compilation, cargo tests, buildq jobs or lane-gate requests were run: the final lane instruction forbids SolidCraft test jobs and assigns execution to cloud CI. No measured geometric results or demonstrated pre-change test failures are claimed. Compile and execute the three filters listed below; inspect coplanar-face sections and the tilted ellipse representation in particular. Screenshots were not captured.

CI filters: `solidcraft-doc exact_sections_and_iso_curves_ignore_reference_tessellation`; `solidcraft-engine intersect_keeps_its_exact_cuts`; `solidcraft-engine isoparametric_curves_of_a_cylinder`.

Changes are unstaged. No commit or push was attempted, following the lane handoff rule; COMMIT_MSG.txt is for the owning runner.
