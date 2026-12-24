set -e
d="$RUNNER_TEMP/home/.local/share/solidcraft/parts-libraries/example-maker.fasteners/1.2.0"
mkdir -p "$d/Fasteners/M6"
cp ../ctl/files/bolt.sc "$d/Fasteners/M6/cap-screw-25.sc"; cp ../ctl/files/washer.sc "$d/Fasteners/M6/washer.sc"
cat > "$d/.solidcraft-library.json" <<'J'
{"id":"example-maker.fasteners","name":"Example fasteners","version":"1.2.0","author":"Example Maker","license":"CC-BY-4.0","repository":"https://github.com/example-maker/fasteners","tag":"v1.2.0","zip_sha256":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}
J
mkdir -p /tmp/lib; ln -s "$d/Fasteners/M6" /tmp/lib/M6; find "$d"
