#include <stdbool.h>

/// Whether a debugger-based JIT enabler (StikDebug, SideStore) has been attached to this app.
bool cairn_jit_enabled(void);

/// Starts the Java server in this process. Returns NULL, or why it could not start.
/// The console is read from *outFd and commands are written to *inFd.
const char *cairn_start(const char *javaHome, const char *gameDir, const char *scripts,
                        int memoryMb, int *outFd, int *inFd);
