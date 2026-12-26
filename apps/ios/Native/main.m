#include <stddef.h>

typedef int (*JLI_Launch_func)(int, const char **, int, const char **, int, const char **,
                               const char *, const char *, const char *, const char *,
                               unsigned char, unsigned char, unsigned char, int);
extern JLI_Launch_func cairn_jli;
extern void cairn_app_main(void);

int main(int argc, char *argv[]) {
    // Java's launcher starts itself again by calling main().
    if (cairn_jli) {
        return cairn_jli(argc, (const char **)argv, 0, NULL, 0, NULL, "1.8.0-internal", "1.8",
                         "java", "openjdk", 0, 1, 0, 1);
    }
    cairn_app_main();
    return 0;
}
