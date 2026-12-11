# Cat food bowl

The builder uses only registered commands and keeps dimensions as parameter expressions.
Face and edge points resolve to the design's persistent topology; no face-name discovery pass
is needed. The ears have arc tips. The underside pad and beans share the bowl body.

These files are staged here because the lane may not write to the workshop directory.
To install and build, run from the repository root on the machine with the CLI:

```sh
mkdir -p /var/home/ray/builds/workshop/sc-catbowl
cp scripts/catbowl/{build.py,rebuild.sh,check.py} /var/home/ray/builds/workshop/sc-catbowl/
cd /var/home/ray/builds/workshop/sc-catbowl
SOLIDCRAFT_CLI=/absolute/path/to/solidcraft-cli bash rebuild.sh
```

`rebuild.sh` builds the 140 mm bowl and overrides its saved parameter to both 100 mm and 180 mm. It
checks each saved history using `eval`, and produces isometric snapshots. The snapshot
command uses the CLI's default background; this CLI has no light-theme option.
`check.py` rejects multiple bodies and checks for zero volume or failed history entries.
Geometry and appearance still require verification with the CLI; they have not been run
in this lane. Cream ear interiors are optional and are not assigned.

After checking the shape and the three reports, copy these two generated assets into the
checkout before building SolidCat:

```sh
cp catbowl.sc /var/tmp/fleet/solidcraft2000/catfix/crates/ui-egui/assets/cat/catbowl.sc
cp catbowl.png /var/tmp/fleet/solidcraft2000/catfix/crates/ui-egui/assets/cat/catbowl.png
```

SolidCat embeds both files at compile time; stock SolidCraft does not reference them.
The first native start without stored UI preferences opens an untitled editable copy.
Subsequent starts retain the usual startup behaviour. The bowl is the first sample card.
