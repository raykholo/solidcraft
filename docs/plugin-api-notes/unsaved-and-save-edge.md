# Unsaved state and the Save edge

We expose `sc.unsaved` as 1 when the current design has unsaved changes, and 0
otherwise. `sc.unsaved_minutes` counts minutes since those changes began. Saving
or switching to a clean design resets that clock. These fields describe the
current design; they do not send design data to a plugin.

We want a companion plugin to remind us to save while we work. It needs the
elapsed time to avoid interrupting every edit, and the Save button's position to
point to the action we can take.

Edge kind 4 (`SAVE`) describes the actual Save toolbar button in view-relative
points. We preserve its full rectangle even outside the usual nearby edge band.
It is a target. It grants no permission to save or intercept closing.
The host records it while a save reminder is due. A plugin can approach it,
and the host can offer Save and Later when the sprite arrives.

In SolidCat, bit 32 of the behaviour mask in host value slot 14 is set while the reminder is due, and clear otherwise.
Later snoozes for the configured interval. Save uses the normal host save path,
including Save As for a new design. We leave closing to the existing close dialog.
This slot replaces SolidCat's earlier behaviour mask; plugins using that mask
need to update their host contract. Plain SolidCraft keeps its existing values.
