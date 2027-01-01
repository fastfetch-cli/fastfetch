#include "packages.h"
#include "common/settings.h"

void ffDetectPackagesImpl(FFPackagesResult* result, FFPackagesOptions* options) {
    if (FF_PACKAGES_IS_ENABLED(options, RPM)) {
        // AIX Toolbox, `/var/lib/rpm` links to `/opt/freeware/packages`
        result->rpm = (uint32_t) ffSettingsGetSQLite3Int(FASTFETCH_TARGET_DIR_ROOT "/var/lib/rpm/rpmdb.sqlite", "SELECT count(*) FROM Name WHERE key != 'gpg-pubkey'");
    }
}
