# Agent cat input

Preferences > Cat offers “When an agent works the app”: `cat_agent` is
`cat` (default), `chase`, or `ignore`. This applies while the agent pointer
is shown in View settings.

The agent is active while shown with a position and either acting out a request
or moved/clicked within two seconds. In cat mode the host swaps the overlay
pointer for the agent position, relative to the overlay rectangle and scaled
to pixels as usual. Slot 14 includes bit 64 (agent cat), plus bit 128 during
a stop's click phase or for 0.25 seconds after an agent ui.click.
The purple arrow is hidden only while the cat overlay is available and drawing;
ripples and command labels remain.

Chase swaps the pointer only after three seconds without physical pointer motion,
button input or scrolling, and sets neither bit. Physical input immediately restores
the person's pointer. Ignore always uses the person's pointer. Synthetic input
does not count as physical activity or riding. Once the agent is idle for more
than two seconds, the overlay returns to the person's pointer.
