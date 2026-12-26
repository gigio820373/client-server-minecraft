#!/bin/bash
mkdir -p prova
adb logcat -c
gradle --no-daemon connectedX64DebugAndroidTest
result=$?
adb logcat -d -s CairnTest:* AndroidRuntime:E > prova/log.txt
cat prova/log.txt
# The shrunk app that people get: it must open and stay open.
adb uninstall dev.cairn.android
adb logcat -c
gradle --no-daemon installX64Release || exit 1
adb shell am start -W -n dev.cairn.android/.MainActivity
sleep 20
adb shell pidof dev.cairn.android || { echo "release app died"; adb logcat -d -s AndroidRuntime:E; exit 1; }
adb logcat -d -s AndroidRuntime:E | grep -q "FATAL EXCEPTION" && { adb logcat -d -s AndroidRuntime:E; exit 1; }
echo "release app opens"
exit $result
