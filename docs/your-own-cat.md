# Your own cat

Choose a coat in Preferences > Cat. From file… remembers the file's contents,
so your cat stays with you even if you move the file. A file that cannot be used
leaves your previous coat in place.

Start with an example in `assets/solidcat/coats/`. Give it a name and change its
colours using `#rrggbb`. You can turn stripes, blaze, and tail tip off with `null`.
Up to three patches or bands can make your cat's markings familiar.
The [coat contract](plugin-api-notes/coat-palette.md) describes every field.

Check a file before opening the app:

```
solidcraft --check-coat my-cat.json
solidcraft-cli cat check-coat my-cat.json
```

Until the matching mask atlas is bundled, the preference preview shows the
original sitting cat. The chosen palette is ready for the plugin's coat shader.
