#!/bin/bash
mkdir -p prova
adb logcat -c
gradle --no-daemon connectedX64DebugAndroidTest
result=$?
adb logcat -d -s CairnTest:* AndroidRuntime:E > prova/log.txt
cat prova/log.txt
gradle --no-daemon installX64Debug
adb shell am start -W -n dev.cairn.android/.MainActivity
sleep 15
adb exec-out screencap -p > prova/schermata.png
exit $result
