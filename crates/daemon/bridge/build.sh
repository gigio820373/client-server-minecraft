#!/bin/sh
# Rebuilds CairnBridge.jar. The stubs are compile-time signatures only and are
# not packaged: at run time the server provides the real Bukkit classes.
set -e
cd "$(dirname "$0")"
out=$(mktemp -d)
javac --release 17 -d "$out" $(find src stubs -name '*.java')
cp src/plugin.yml "$out/"
jar --create --date=2026-01-01T00:00:00Z --file CairnBridge.jar -C "$out" dev -C "$out" plugin.yml
rm -rf "$out"
