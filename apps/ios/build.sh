#!/bin/bash
# Builds Cairn.ipa (unsigned: SideStore or AltStore sign it on the device). Needs macOS with Xcode.
set -euo pipefail
cd "$(dirname "$0")"
# A fresh folder each time: nothing old ends up in the app.
mkdir -p build
OUT=$(mktemp -d build/work.XXXXXX)
APP=$OUT/Payload/Cairn.app
JAVA="$APP/java_runtimes/java-25-openjdk"
mkdir -p "$JAVA" "$OUT/java"

SDK=$(xcrun --sdk iphoneos --show-sdk-path)
for source in jvm main; do
  xcrun --sdk iphoneos clang -target arm64-apple-ios17.0 -isysroot "$SDK" -fobjc-arc -O2 -c "Native/$source.m" -o "$OUT/$source.o"
done
xcrun --sdk iphoneos swiftc -target arm64-apple-ios17.0 -sdk "$SDK" -O -parse-as-library -swift-version 5 \
  -import-objc-header Native/jvm.h Sources/*.swift "$OUT/jvm.o" "$OUT/main.o" -o "$APP/Cairn"

cp Info.plist Resources/*.js NOTICE.md LICENSE "$APP/"

# OpenJDK 25 built for iOS by the Amethyst project.
curl -fsSL https://assets.angelauramc.dev/openjdk/ios-arm64/jre25-ios-aarch64.zip -o "$OUT/java/jre.zip"
shasum -a 256 "$OUT/java/jre.zip"
if [ -n "${JRE_SHA256:-}" ]; then echo "$JRE_SHA256  $OUT/java/jre.zip" | shasum -a 256 -c -; fi
unzip -q "$OUT/java/jre.zip" -d "$OUT/java"
# Headers and debugging files are not needed on the device.
tar xf "$OUT"/java/jre25-*.tar.xz -C "$JAVA" --exclude='*include*' --exclude='*jmods*' --exclude='*man/*' \
  --exclude='*ct.sym' --exclude='*src.zip' --exclude='*jspawnhelper' --exclude='*libjsig.dylib'
test -f "$JAVA/lib/libjli.dylib"

codesign -f -s - --entitlements Entitlements.plist "$APP/Cairn"
(cd "$OUT" && zip -qry ../Cairn.ipa Payload)
ls -lh build/Cairn.ipa
