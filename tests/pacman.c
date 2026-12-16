#include "common/io.h"
#include "detection/packages/packages.h"

#include <stdlib.h>

static void writeFixture(const char* path, const char* text) {
    if (!ffWriteFileData(path, strlen(text), text)) {
        perror(path);
        exit(1);
    }
}

static void checkCount(const char* config, uint32_t expected) {
    writeFixture("pacman-test/etc/pacman.conf", config);
    FF_STRBUF_AUTO_DESTROY baseDir = ffStrbufCreateS("pacman-test");
    uint32_t actual = ffPackagesGetPacman(&baseDir);
    if (actual != expected) {
        fprintf(stderr, "%sExpected %u packages, got %u\n", config, expected, actual);
        exit(1);
    }
}

int main(void) {
    // A nonempty default database makes a silent fallback visible.
    writeFixture("pacman-test/var/lib/pacman/local/a/desc", "a");
    writeFixture("pacman-test/alt/var/lib/pacman/local/a/desc", "a");
    writeFixture("pacman-test/alt/var/lib/pacman/local/b/desc", "b");
    writeFixture("pacman-test/db/local/a/desc", "a");
    writeFixture("pacman-test/db/local/b/desc", "b");
    writeFixture("pacman-test/db/local/c/desc", "c");
    writeFixture("pacman-test/db # note/local/a/desc", "a");
    writeFixture("pacman-test/db # note/local/b/desc", "b");
    writeFixture("pacman-test/etc/root.conf", "RootDir = /alt\n");
    writeFixture("pacman-test/etc/02.conf", "DBPath = /var/lib/pacman\n");
    writeFixture("pacman-test/etc/01.conf", "DBPath = /db/\n");
    writeFixture("pacman-test/etc/.hidden.conf", "DBPath = /var/lib/pacman\n");
    writeFixture("pacman-test/etc/nested.conf", "Include = /etc/0*.conf\n");
    writeFixture("pacman-test/etc/repo.conf", "[core]\n");
    writeFixture("pacman-test/etc/options.conf", "[options]\nDBPath = /db\n");
    writeFixture("pacman-test/etc/options-header.conf", "[options]\n");
    writeFixture("pacman-test/etc/loop.conf", "Include=/etc/loop.conf\n");

    checkCount("[options]\nRootDir=/alt\n", 2);
    checkCount("[options]\nDBPath=/db\nRootDir=/alt\n", 3);
    // pacman only treats a line as a comment when its first non-space character is '#'.
    checkCount("[options]\n  # DBPath = /db\n#Include = /etc/01.conf\nRootDir = /alt\n", 2);
    checkCount("[options]\nDBPath = /db # note\n", 2);
    checkCount("[options]\nInclude = /etc/root.conf\n", 2);
    checkCount("[options]\nInclude = /etc/01.conf\n", 3);
    checkCount("[options]\nRootDir=/alt\nInclude=/etc/nested.conf\n", 3);
    checkCount("[options]\nInclude=/etc/*.conf\n", 3);
    checkCount("[options]\nInclude=/etc/0[12].conf\n", 3);
    checkCount("[options]\nInclude=/etc/missing-?.conf\nRootDir=/alt\n", 2);
    checkCount("[options]\nInclude=/etc/root.conf\nDBPath=/db\n", 3);
    checkCount("[options]\n[core]\nInclude = /etc/01.conf\n", 1);
    checkCount("[core]\nInclude = /etc/options.conf\n", 3);
    checkCount("[core]\nInclude = /etc/options-header.conf\nDBPath=/db\n", 3);
    checkCount("[options]\nInclude=/etc/repo.conf\nDBPath=/db\n", 1);
    checkCount("[options]\nInclude=/etc/loop.conf\n", 1);
    return 0;
}
