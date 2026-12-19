# Yarn ball

In SolidCat, **Yarn ball** on the cat's card and in its menu toggles the ball.
The label becomes **Put the yarn away** while it is out. Slot 14 of the cat's
values includes bit 256 while the ball is out. After 120 seconds without a
press on its click-taking sprite, the host clears that bit. Each press restarts
the timer; motion and feeding or petting the cat do not.

The shader owns the ball's position, velocity, thread, and grabbed state.
`sc.buttons & 1u` reports the primary button held over the focused view;
`sc.clicks` counts sprite presses. A press on a click-taking sprite owns the
whole drag, including release, so throwing the ball does not orbit the view.
The shader exposes the ball as its click-taking sprite while yarn is out.
