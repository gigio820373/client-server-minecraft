// Starting Java inside an iOS app. The JIT handling follows Amethyst iOS
// (https://github.com/AngelAuraMC/Amethyst-iOS), GPL-3.0.
#import <Foundation/Foundation.h>
#include <dirent.h>
#include <dlfcn.h>
#include <mach/mach.h>
#include <pthread.h>
#include <signal.h>
#include <sys/mman.h>
#include <unistd.h>
#include "jvm.h"

#define CS_DEBUGGED 0x10000000
int csops(pid_t pid, unsigned int ops, void *useraddr, size_t usersize);

typedef int (*JLI_Launch_func)(int, const char **, int, const char **, int, const char **,
                               const char *, const char *, const char *, const char *,
                               unsigned char, unsigned char, unsigned char, int);

// Set before Java starts: the Java launcher may call main() again.
JLI_Launch_func cairn_jli;

__attribute__((noinline, optnone, naked)) static void *jit26CreateRegionLegacy(size_t len) {
    asm("brk #0x69 \n ret");
}
__attribute__((noinline, optnone, naked)) static void jit26SendScript(const char *script, size_t len) {
    asm("mov x16, #2 \n brk #0xf00d \n ret");
}
__attribute__((noinline, optnone, naked)) static void jit26SetDetachAfterFirstBr(int value) {
    asm("mov x16, #3 \n brk #0xf00d \n ret");
}

bool cairn_jit_enabled(void) {
    int flags = 0;
    csops(getpid(), 0, &flags, sizeof(flags));
    return (flags & CS_DEBUGGED) != 0;
}

static bool canMapExecutable(void) {
    uint32_t *map = mmap(NULL, getpagesize(), PROT_READ | PROT_WRITE, MAP_ANONYMOUS | MAP_SHARED, -1, 0);
    if (map == MAP_FAILED) return false;
    *map = 0xFFFFFFFF;
    int result = mprotect(map, getpagesize(), PROT_READ | PROT_EXEC);
    munmap(map, getpagesize());
    return result == 0;
}

/// Devices with Apple's Trusted Execution Monitor need the debugger to prepare the JIT memory.
static bool hasTXM(void) {
    DIR *d = opendir("/private/preboot");
    if (!d) {
        NSUInteger (*answer)(NSString *) = dlsym(RTLD_DEFAULT, "MGGetSInt64Answer");
        NSUInteger chip = answer ? answer(@"ChipID") : 0;
        switch (chip) {
            case 0x8020: case 0x8027: return false;
            case 0x8030: case 0x8101: case 0x8103:
                if (@available(iOS 27.0, *)) return true;
                return false;
            default: return true;
        }
    }
    struct dirent *entry;
    char path[PATH_MAX] = "";
    while ((entry = readdir(d)) != NULL) {
        if (strlen(entry->d_name) == 96) {
            snprintf(path, sizeof(path),
                     "/private/preboot/%s/usr/standalone/firmware/FUD/Ap,TrustedExecutionMonitor.img4", entry->d_name);
            break;
        }
    }
    closedir(d);
    return path[0] && access(path, F_OK) == 0;
}

static NSArray<NSString *> *launchArguments;

static void *runJava(void *unused) {
    int count = (int)launchArguments.count;
    const char **argv = calloc(count + 1, sizeof(char *));
    for (int i = 0; i < count; i++) argv[i] = strdup(launchArguments[i].UTF8String);
    signal(SIGSEGV, SIG_DFL);
    signal(SIGPIPE, SIG_DFL);
    signal(SIGBUS, SIG_DFL);
    signal(SIGILL, SIG_DFL);
    signal(SIGFPE, SIG_DFL);
    int code = cairn_jli(count, argv, 0, NULL, 0, NULL, "1.8.0-internal", "1.8", "java", "openjdk", 0, 1, 0, 1);
    fprintf(stderr, "Java si è fermato (codice %d). Chiudi e riapri l'app per ripartire.\n", code);
    return NULL;
}

const char *cairn_start(const char *javaHome, const char *gameDir, const char *scripts,
                        int memoryMb, int *outFd, int *inFd) {
    static bool started = false;
    if (started) return "Java è già partito: chiudi e riapri l'app.";
    if (!cairn_jit_enabled()) return "Il JIT non è attivo: abilitalo con StikDebug o SideStore, poi riprova.";

    bool mirrored = false;
    if (@available(iOS 26.0, *)) mirrored = !canMapExecutable();
    if (mirrored && hasTXM()) {
        static void *region;
        if (!region) region = jit26CreateRegionLegacy(getpagesize());
        if ((uint32_t)(uintptr_t)region != 0x690000E0) {
            return "Questo dispositivo richiede lo script universale: in StikDebug assegna UniversalJIT26.js (lo trovi nei File di Cairn) e riapri l'app.";
        }
        NSString *extension = [NSString stringWithContentsOfFile:
            [@(scripts) stringByAppendingPathComponent:@"UniversalJIT26Extension.js"]
            encoding:NSUTF8StringEncoding error:nil];
        if (!extension) return "Manca uno script nell'app.";
        jit26SendScript(extension.UTF8String, extension.length);
        jit26SetDetachAfterFirstBr(1);
        task_set_exception_ports(mach_task_self(), EXC_MASK_BAD_ACCESS, 0, EXCEPTION_DEFAULT, MACHINE_THREAD_STATE);
    }

    NSString *home = @(javaHome);
    NSString *jli = [home stringByAppendingPathComponent:@"lib/libjli.dylib"];
    setenv("JAVA_HOME", javaHome, 1);
    setenv("INTERNAL_JLI_PATH", jli.UTF8String, 1);
    void *library = dlopen(jli.UTF8String, RTLD_GLOBAL);
    if (!library) {
        static char why[1024];
        snprintf(why, sizeof(why), "Java non si carica: %s", dlerror());
        return why;
    }
    cairn_jli = (JLI_Launch_func)dlsym(library, "JLI_Launch");
    if (!cairn_jli) return "Java incompleto nell'app.";

    int output[2], input[2];
    if (pipe(output) || pipe(input) || chdir(gameDir)) return "Non riesco a preparare la console.";
    dup2(output[1], STDOUT_FILENO);
    dup2(output[1], STDERR_FILENO);
    dup2(input[0], STDIN_FILENO);
    setvbuf(stdout, NULL, _IOLBF, 0);
    *outFd = output[0];
    *inFd = input[1];

    NSMutableArray *args = [NSMutableArray arrayWithArray:@[
        [home stringByAppendingPathComponent:@"bin/java"],
        @"-XstartOnFirstThread",
        @"-Xms128M",
        [NSString stringWithFormat:@"-Xmx%dM", memoryMb],
        @"-XX:+UseSerialGC",
        @"-XX:+UnlockExperimentalVMOptions",
        @"-XX:+DisablePrimordialThreadGuardPages",
        @"-XX:-UseCompressedClassPointers",
        @"-Djava.awt.headless=true",
        @"-Dlog4j2.formatMsgNoLookups=true",
        @"-Dio.netty.transport.noNative=true",
        [NSString stringWithFormat:@"-Duser.dir=%s", gameDir],
        [NSString stringWithFormat:@"-Duser.home=%s", gameDir],
    ]];
    if (@available(iOS 26.0, *)) [args addObject:@"-XX:+MirrorMappedCodeCache"];
    [args addObjectsFromArray:@[@"-jar", @"server.jar", @"nogui"]];
    launchArguments = args;

    pthread_attr_t attributes;
    pthread_attr_init(&attributes);
    pthread_attr_setstacksize(&attributes, 8 << 20);
    pthread_t thread;
    if (pthread_create(&thread, &attributes, runJava, NULL)) return "Non riesco ad avviare Java.";
    started = true;
    return NULL;
}
