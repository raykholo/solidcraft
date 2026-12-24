# SolidCat moves to SolidCraft v0.71.0

SolidCat now has everything SolidCraft v0.71.0 brought, and keeps everything it had: the cat and its
breeds, the start page with its lessons, plugin panels and overlays, panels that fit a small window,
two fingers to turn the model while a tool is open, and unsaved designs kept in the browser.

## What you'll notice

- **A new look for the 3D view.** SolidCraft's Clean studio is the default: soft light, satin metal,
  and light edge lines. The look before it is in Preferences as Classic. The light for both is part
  of the app, so nothing is worked out at the start.
- **Soft contact shadows (ambient occlusion) are on by default.** They turn on once for everyone; turn
  them off in Preferences and they stay off. Where they'd make turning the model slow, the app leaves
  them out while the view moves.
- **The Radial context menu can hold your own tools**, and there are SolidCraft's other new features
  and fixes since v0.70.0.
- **A plugin's form waits for its answer.** If you press Run while a plugin is still filling in the
  form, it runs with the values you're about to see.
- **A plugin's surface analysis stays on** after its command ends.
- **Plugins you already have keep working.** Their panels look and act as before.
- SolidCat in the browser still leaves out IGES, FreeCAD, Rhino, Creo, and OpenUSD files, and says so, also
  when a link opens one. Before, such a link said the design was damaged.

## For stock SolidCraft

Built without the `solidcat` feature, the app keeps v0.71.0's own behavior for sketches on a face, the
Dimension tool, tool hints, and Fit in linked views. The plugin additions (more panel controls, overlays, and permissions)
are in every build, as they were before.

## Before this is released

- Nothing here has been built or tested yet.
- `THIRD-PARTY-LICENSES.txt` and the generated plugin UI files need to be made again.
