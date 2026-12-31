## What changes for you

You can now put press-in nuts, flush nuts, studs, and blind standoffs into a sheet or plate from one dialog. The holes and the parts come together, and stay together.

There are two new buttons under **Assemble › Components**:

- **Amalgamate** places a tool at the places you pick.
- **Amalgam Tag** turns a design of your own into such a tool.

## Placing two press-in nuts

1. Draw a sketch on the sheet with a point where each nut goes, and finish it.
2. Open **Assemble › Components › Amalgamate**.
3. Set **Tool** to **Press-in nut** and choose the **Configuration**, such as M3.
4. With **Places** active, pick the two sketch points.
5. Pick the sheet under **Remove from**. Its thickness is filled in for you, unless you typed one.
6. Leave **New bodies** on and press **OK**.

You get two holes in the sheet, which also show in the flat pattern, and one nut component placed twice. The parts list has one row with a count of two.

Move a sketch point, and its hole and nut follow. Turn **New bodies** off, and you get the holes alone. A tool that needs a hole can't be placed without a body to cut.

## Good to know

- A place is always a named point: a sketch point, a circle centre, or a joint origin. Clicking a face doesn't make a place, and the dialog says what to do instead.
- Each place cuts first and joins second.
- Patterns copy the holes and the parts. Mirror works for tools without New bodies, and says so otherwise.
- Editing a tool's file changes nothing until you run **Update Links**, which refreshes the holes and the parts together. If a tool can't be read, it stays as it was and the others still update.
- Copying a part gives the copy its own nuts, once. A packaged design keeps its nuts with their holes and needs no tool file.
- A joint attached to a placed nut isn't carried over when you copy the part.

## Testing

Tests are written for placing, patterns, sheets, Update Links, copying, packaging, and the dialogs. They have not been run yet, and the change has not been compiled yet. Screenshots of the two dialogs are still to be added.
