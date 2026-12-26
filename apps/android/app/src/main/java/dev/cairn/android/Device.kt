package dev.cairn.android

import android.app.ActivityManager
import android.content.Context
import android.os.Build
import android.os.PowerManager
import android.os.StatFs
import android.system.Os
import java.io.File

/** What Android lets an ordinary app know about the device. No root, nothing private. */
object Device {
    fun hardware(context: Context): AutoTune.Hardware {
        val activity = context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        val memory = ActivityManager.MemoryInfo().also(activity::getMemoryInfo)
        val power = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        val threads = Runtime.getRuntime().availableProcessors()
        // The top speed of each thread tells the fast ones from the slow ones, when readable.
        val speeds = (0 until threads).mapNotNull { i ->
            runCatching { File("/sys/devices/system/cpu/cpu$i/cpufreq/cpuinfo_max_freq").readText().trim().toLong() }.getOrNull()
        }
        val slow = if (speeds.size == threads && speeds.distinct().size > 1) speeds.count { it == speeds.min() } else null
        return AutoTune.Hardware(
            arch = runCatching { Os.uname().machine }.getOrDefault("sconosciuta"),
            is64Bit = Build.SUPPORTED_64_BIT_ABIS.isNotEmpty(),
            threads = threads,
            fastCores = slow?.let { threads - it },
            slowCores = slow,
            totalMb = (memory.totalMem / 1_048_576).toInt(),
            availableMb = (memory.availMem / 1_048_576).toInt(),
            lowRam = activity.isLowRamDevice,
            freeDiskMb = runCatching { StatFs(context.filesDir.path).availableBytes / 1_048_576 }.getOrNull(),
            hot = if (Build.VERSION.SDK_INT >= 29) power.currentThermalStatus >= PowerManager.THERMAL_STATUS_SEVERE else null,
            powerSave = power.isPowerSaveMode,
        )
    }

    /** The same facts in words. */
    fun describe(context: Context): List<String> {
        val hw = hardware(context)
        val power = context.getSystemService(Context.POWER_SERVICE) as PowerManager
        val cores = if (hw.fastCores == null) "veloci e lenti non distinguibili" else "${hw.fastCores} veloci, ${hw.slowCores} a risparmio"
        return listOfNotNull(
            "Android ${Build.VERSION.RELEASE} · ${hw.arch}",
            if (Build.VERSION.SDK_INT >= 31) "Chip: ${Build.SOC_MANUFACTURER} ${Build.SOC_MODEL}" else null,
            "Processore: ${hw.threads} thread ($cores). I core fisici non sono rilevabili.",
            "Memoria: ${hw.totalMb} MB in tutto, ${hw.availableMb ?: "?"} MB liberi ora",
            "Java: 25, incluso nell'app (${if (hw.is64Bit) "64" else "32"} bit)",
            "Spazio libero: ${hw.freeDiskMb?.let { "$it MB" } ?: "non rilevabile"} · tipo di memoria interna non rilevabile",
            "Temperatura: " + when (hw.hot) { true -> "molto alta, sta rallentando"; false -> "normale"; null -> "non rilevabile su questa versione" },
            "Risparmio energetico: ${if (hw.powerSave == true) "attivo" else "spento"}",
            if (power.isIgnoringBatteryOptimizations(context.packageName)) "Cairn può lavorare in background senza limiti"
            else "Android può limitare Cairn in background: vedi \"Togli il risparmio batteria\"",
        )
    }
}
