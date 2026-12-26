#!/bin/sh
# Tests of the helper's logic that needs no server.
set -e
cd "$(dirname "$0")"
out=$(mktemp -d)
javac --release 17 -d "$out" src/dev/cairn/bridge/Plan.java src/dev/cairn/bridge/Craft.java src/dev/cairn/bridge/Area.java src/dev/cairn/bridge/Rules.java test/dev/cairn/bridge/HelperTest.java
java -cp "$out" dev.cairn.bridge.HelperTest
rm -rf "$out"
