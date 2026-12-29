#include "fastfetch.h"
#include "common/settings.h"
#include "common/library.h"
#include "common/thread.h"
#include "common/io.h"
#include "common/debug.h"

#include <string.h>

#if defined(FF_HAVE_GIO) || defined(FF_HAVE_DCONF)
    #include <glib.h>

typedef struct GVariantGetters {
    FF_LIBRARY_SYMBOL(g_variant_dup_string)
    FF_LIBRARY_SYMBOL(g_variant_get_boolean)
    FF_LIBRARY_SYMBOL(g_variant_get_int32)
    FF_LIBRARY_SYMBOL(g_variant_unref)
} GVariantGetters;

static FFvariant getGVariantValue(GVariant* variant, FFvarianttype type, const GVariantGetters* variantGetters) {
    FFvariant result;

    if (variant == nullptr) {
        result = FF_VARIANT_NULL;
    } else if (type == FF_VARIANT_TYPE_STRING) {
        result = (FFvariant) { .strValue = variantGetters->ffg_variant_dup_string(variant, nullptr) }; // Dup string, so that variant itself can be freed
    } else if (type == FF_VARIANT_TYPE_BOOL) {
        result = (FFvariant) { .boolValue = (bool) variantGetters->ffg_variant_get_boolean(variant), .boolValueSet = true };
    } else if (type == FF_VARIANT_TYPE_INT) {
        result = (FFvariant) { .intValue = variantGetters->ffg_variant_get_int32(variant) };
    } else {
        result = FF_VARIANT_NULL;
    }

    if (variant) {
        variantGetters->ffg_variant_unref(variant);
    }

    return result;
}
#endif // FF_HAVE_GIO || FF_HAVE_DCONF

#ifdef FF_HAVE_GIO
    #include <gio/gio.h>

typedef struct GSettingsData {
    FF_LIBRARY_SYMBOL(g_settings_schema_source_lookup)
    FF_LIBRARY_SYMBOL(g_settings_schema_has_key)
    FF_LIBRARY_SYMBOL(g_settings_new_full)
    FF_LIBRARY_SYMBOL(g_settings_get_value)
    FF_LIBRARY_SYMBOL(g_settings_get_user_value)
    FF_LIBRARY_SYMBOL(g_settings_get_default_value)
    FF_LIBRARY_SYMBOL(g_settings_schema_source_get_default)
    GSettingsSchemaSource* schemaSource;
    GVariantGetters variantGetters;

    bool inited;
} GSettingsData;

static const GSettingsData* getGSettingsData(void) {
    static GSettingsData data;

    if (!data.inited) {
        data.inited = true;
        FF_LIBRARY_LOAD(libgsettings, nullptr, "libgio-2.0" FF_LIBRARY_EXTENSION, 1);
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data, g_settings_schema_source_lookup, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data, g_settings_schema_has_key, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data, g_settings_new_full, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data, g_settings_get_value, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data, g_settings_get_user_value, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data, g_settings_get_default_value, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data, g_settings_schema_source_get_default, nullptr)

        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data.variantGetters, g_variant_dup_string, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data.variantGetters, g_variant_get_boolean, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data.variantGetters, g_variant_get_int32, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libgsettings, data.variantGetters, g_variant_unref, nullptr);

        data.schemaSource = data.ffg_settings_schema_source_get_default();
        if (data.schemaSource) {
            libgsettings = nullptr;
        }
    }
    if (!data.schemaSource) {
        return nullptr;
    }

    return &data;
}

FFvariant ffSettingsGetGSettings(const char* schemaName, const char* path, const char* key, FFvarianttype type) {
    const GSettingsData* data = getGSettingsData();
    if (data == nullptr) {
        return FF_VARIANT_NULL;
    }

    GSettingsSchema* schema = data->ffg_settings_schema_source_lookup(data->schemaSource, schemaName, true);
    if (schema == nullptr) {
        return FF_VARIANT_NULL;
    }

    if (data->ffg_settings_schema_has_key(schema, key) == false) {
        return FF_VARIANT_NULL;
    }

    GSettings* settings = data->ffg_settings_new_full(schema, nullptr, path);
    if (settings == nullptr) {
        return FF_VARIANT_NULL;
    }

    GVariant* variant = data->ffg_settings_get_value(settings, key);
    if (variant != nullptr) {
        return getGVariantValue(variant, type, &data->variantGetters);
    }

    variant = data->ffg_settings_get_user_value(settings, key);
    if (variant != nullptr) {
        return getGVariantValue(variant, type, &data->variantGetters);
    }

    variant = data->ffg_settings_get_default_value(settings, key);
    return getGVariantValue(variant, type, &data->variantGetters);
}
#else  // FF_HAVE_GIO
FFvariant ffSettingsGetGSettings(const char* schemaName, const char* path, const char* key, FFvarianttype type) {
    FF_UNUSED(schemaName, path, key, type)
    return FF_VARIANT_NULL;
}
#endif // FF_HAVE_GIO

#ifdef FF_HAVE_DCONF
    #include <dconf.h>

typedef struct DConfData {
    FF_LIBRARY_SYMBOL(dconf_client_read_full)
    FF_LIBRARY_SYMBOL(dconf_client_new)
    GVariantGetters variantGetters;
    DConfClient* client;

    bool inited;
} DConfData;

static const DConfData* getDConfData(void) {
    static DConfData data;

    if (!data.inited) {
        data.inited = true;

        FF_LIBRARY_LOAD(libdconf, nullptr, "libdconf" FF_LIBRARY_EXTENSION, 2);
        FF_LIBRARY_LOAD_SYMBOL_VAR(libdconf, data, dconf_client_read_full, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libdconf, data, dconf_client_new, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libdconf, data.variantGetters, g_variant_dup_string, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libdconf, data.variantGetters, g_variant_get_boolean, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libdconf, data.variantGetters, g_variant_get_int32, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libdconf, data.variantGetters, g_variant_unref, nullptr)

        data.client = data.ffdconf_client_new();
        if (data.client) {
            libdconf = nullptr;
        }
    }
    if (!data.client) {
        return nullptr;
    }

    return &data;
}

FFvariant ffSettingsGetDConf(const char* key, FFvarianttype type) {
    const DConfData* data = getDConfData();
    if (data == nullptr) {
        return FF_VARIANT_NULL;
    }

    GVariant* variant = data->ffdconf_client_read_full(data->client, key, DCONF_READ_FLAGS_NONE, nullptr);
    if (variant != nullptr) {
        return getGVariantValue(variant, type, &data->variantGetters);
    }

    variant = data->ffdconf_client_read_full(data->client, key, DCONF_READ_USER_VALUE, nullptr);
    if (variant != nullptr) {
        return getGVariantValue(variant, type, &data->variantGetters);
    }

    variant = data->ffdconf_client_read_full(data->client, key, DCONF_READ_DEFAULT_VALUE, nullptr);
    return getGVariantValue(variant, type, &data->variantGetters);
}
#else  // FF_HAVE_DCONF
FFvariant ffSettingsGetDConf(const char* key, FFvarianttype type) {
    FF_UNUSED(key, type)
    return FF_VARIANT_NULL;
}
#endif // FF_HAVE_DCONF

FFvariant ffSettingsGetGnome(const char* dconfKey, const char* gsettingsSchemaName, const char* gsettingsPath, const char* gsettingsKey, FFvarianttype type) {
    FFvariant gsettings = ffSettingsGetGSettings(gsettingsSchemaName, gsettingsPath, gsettingsKey, type);

    if (
        (type == FF_VARIANT_TYPE_BOOL && gsettings.boolValueSet) ||
        (type != FF_VARIANT_TYPE_BOOL && gsettings.strValue != nullptr)) {
        return gsettings;
    }

    return ffSettingsGetDConf(dconfKey, type);
}

#ifdef FF_HAVE_DBUS
    #include "common/dbus.h"

FFvariant ffSettingsGetXFConf(const char* channelName, const char* propertyName, FFvarianttype type) {
    FF_DBUS_AUTO_DESTROY_DATA FFDBusData dbus = {};
    if (ffDBusLoadData(DBUS_BUS_SESSION, &dbus) != nullptr) {
        return FF_VARIANT_NULL;
    }

    DBusMessage* reply = ffDBusGetMethodReply(&dbus, "org.xfce.Xfconf", "/org/xfce/Xfconf", "org.xfce.Xfconf", "GetProperty", channelName, propertyName);
    if (!reply) {
        return FF_VARIANT_NULL;
    }

    DBusMessageIter rootIterator;
    if (!dbus.lib->ffdbus_message_iter_init(reply, &rootIterator)) {
        dbus.lib->ffdbus_message_unref(reply);
        return FF_VARIANT_NULL;
    }

    if (type == FF_VARIANT_TYPE_INT) {
        int64_t value;
        if (ffDBusGetInt(&dbus, &rootIterator, &value)) {
            dbus.lib->ffdbus_message_unref(reply);
            return (FFvariant) { .intValue = (int32_t) value };
        }
        dbus.lib->ffdbus_message_unref(reply);
        return FF_VARIANT_NULL;
    }

    if (type == FF_VARIANT_TYPE_STRING) {
        FFstrbuf value = ffStrbufCreate();
        if (ffDBusGetString(&dbus, &rootIterator, &value)) {
            dbus.lib->ffdbus_message_unref(reply);
            return (FFvariant) { .strValue = value.chars }; // Leaks value.chars
        }
        dbus.lib->ffdbus_message_unref(reply);
        return FF_VARIANT_NULL;
    }

    if (type == FF_VARIANT_TYPE_BOOL) {
        bool value;
        if (ffDBusGetBool(&dbus, &rootIterator, &value)) {
            dbus.lib->ffdbus_message_unref(reply);
            return (FFvariant) { .boolValue = value, .boolValueSet = true };
        }
    }

    dbus.lib->ffdbus_message_unref(reply);
    return FF_VARIANT_NULL;
}

    #define FF_DBUS_ITER_CONTINUE(dbus, iterator)                \
        {                                                        \
            if (!(dbus).lib->ffdbus_message_iter_next(iterator)) \
                break;                                           \
            continue;                                            \
        }

FFvariant ffSettingsGetXFConfFirstMatch(const char* channelName, const char* propertyPrefix, FFvarianttype type, void* data, FFTestXfconfPropCallback* cb) {
    FF_DBUS_AUTO_DESTROY_DATA FFDBusData dbus = {};
    if (ffDBusLoadData(DBUS_BUS_SESSION, &dbus) != nullptr) {
        return FF_VARIANT_NULL;
    }

    DBusMessage* reply = ffDBusGetMethodReply(&dbus, "org.xfce.Xfconf", "/org/xfce/Xfconf", "org.xfce.Xfconf", "GetAllProperties", channelName, propertyPrefix);
    if (!reply) {
        return FF_VARIANT_NULL;
    }

    DBusMessageIter rootIterator;
    if (!dbus.lib->ffdbus_message_iter_init(reply, &rootIterator)) {
        dbus.lib->ffdbus_message_unref(reply);
        return FF_VARIANT_NULL;
    }

    DBusMessageIter arrayIterator;
    dbus.lib->ffdbus_message_iter_recurse(&rootIterator, &arrayIterator);

    while (true) {
        if (dbus.lib->ffdbus_message_iter_get_arg_type(&arrayIterator) != DBUS_TYPE_DICT_ENTRY) {
            FF_DBUS_ITER_CONTINUE(dbus, &arrayIterator)
        }

        DBusMessageIter dictIterator;
        dbus.lib->ffdbus_message_iter_recurse(&arrayIterator, &dictIterator);

        const char* key;
        dbus.lib->ffdbus_message_iter_get_basic(&dictIterator, &key);

        if (cb(data, key)) {
            FF_DBUS_ITER_CONTINUE(dbus, &arrayIterator)
        }
        dbus.lib->ffdbus_message_iter_next(&dictIterator);

        if (type == FF_VARIANT_TYPE_INT) {
            int64_t value;
            if (ffDBusGetInt(&dbus, &dictIterator, &value)) {
                dbus.lib->ffdbus_message_unref(reply);
                return (FFvariant) { .intValue = (int32_t) value };
            }
            dbus.lib->ffdbus_message_unref(reply);
            return FF_VARIANT_NULL;
        }

        if (type == FF_VARIANT_TYPE_STRING) {
            FFstrbuf value = ffStrbufCreate();
            if (ffDBusGetString(&dbus, &dictIterator, &value)) {
                dbus.lib->ffdbus_message_unref(reply);
                return (FFvariant) { .strValue = value.chars }; // Leaks value.chars
            }
            dbus.lib->ffdbus_message_unref(reply);
            return FF_VARIANT_NULL;
        }

        if (type == FF_VARIANT_TYPE_BOOL) {
            bool value;
            if (ffDBusGetBool(&dbus, &dictIterator, &value)) {
                dbus.lib->ffdbus_message_unref(reply);
                return (FFvariant) { .boolValue = value, .boolValueSet = true };
            }
        }

        dbus.lib->ffdbus_message_unref(reply);
        return FF_VARIANT_NULL;
    }

    dbus.lib->ffdbus_message_unref(reply);
    return FF_VARIANT_NULL;
}

void ffSettingsGetXFConfProperties(const char* channelName, const char* propertyPrefix, FFXfconfPropValueCallback* cb, void* data) {
    FF_DBUS_AUTO_DESTROY_DATA FFDBusData dbus = {};
    if (ffDBusLoadData(DBUS_BUS_SESSION, &dbus) != nullptr) {
        return;
    }

    DBusMessage* reply = ffDBusGetMethodReply(&dbus, "org.xfce.Xfconf", "/org/xfce/Xfconf", "org.xfce.Xfconf", "GetAllProperties", channelName, propertyPrefix);
    if (!reply) {
        return;
    }

    DBusMessageIter rootIterator;
    if (!dbus.lib->ffdbus_message_iter_init(reply, &rootIterator)) {
        dbus.lib->ffdbus_message_unref(reply);
        return;
    }

    DBusMessageIter arrayIterator;
    dbus.lib->ffdbus_message_iter_recurse(&rootIterator, &arrayIterator);

    while (true) {
        if (dbus.lib->ffdbus_message_iter_get_arg_type(&arrayIterator) != DBUS_TYPE_DICT_ENTRY) {
            FF_DBUS_ITER_CONTINUE(dbus, &arrayIterator)
        }

        DBusMessageIter dictIterator;
        dbus.lib->ffdbus_message_iter_recurse(&arrayIterator, &dictIterator);

        const char* key;
        dbus.lib->ffdbus_message_iter_get_basic(&dictIterator, &key);
        dbus.lib->ffdbus_message_iter_next(&dictIterator);

        FFstrbuf value = ffStrbufCreate();
        bool gotValue = ffDBusGetString(&dbus, &dictIterator, &value);
        bool cont = gotValue ? cb(data, key, value.chars) : true;
        ffStrbufDestroy(&value);
        if (!cont) {
            break;
        }
        dbus.lib->ffdbus_message_iter_next(&arrayIterator);
    }

    dbus.lib->ffdbus_message_unref(reply);
}
#else  // FF_HAVE_DBUS
FFvariant ffSettingsGetXFConf(const char* channelName, const char* propertyName, FFvarianttype type) {
    FF_UNUSED(channelName, propertyName, type)
    return FF_VARIANT_NULL;
}
FFvariant ffSettingsGetXFConfFirstMatch(const char* channelName, const char* propertyPrefix, FFvarianttype type, void* data, FFTestXfconfPropCallback* cb) {
    FF_UNUSED(channelName, propertyPrefix, type, data, cb);
    return FF_VARIANT_NULL;
}
void ffSettingsGetXFConfProperties(const char*, const char*, FFXfconfPropValueCallback*, void*) {}
#endif // FF_HAVE_DBUS

bool ffSettingsGetPlasmaCurrentActivity(FFstrbuf* result) {
#ifdef FF_HAVE_DBUS
    FF_DBUS_AUTO_DESTROY_DATA FFDBusData dbus = {};
    if (ffDBusLoadData(DBUS_BUS_SESSION, &dbus) != nullptr) {
        return false;
    }
    return ffDBusGetPropertyString(&dbus, "org.kde.ActivityManager", "/ActivityManager/Activities", "org.kde.ActivityManager.Activities", "CurrentActivity", result);
#else
    FF_UNUSED(result)
    return false;
#endif
}

#ifdef FF_HAVE_SQLITE3
    #include <sqlite3.h>

typedef struct SQLiteData {
    FF_LIBRARY_SYMBOL(sqlite3_open_v2)
    FF_LIBRARY_SYMBOL(sqlite3_prepare_v2)
    FF_LIBRARY_SYMBOL(sqlite3_step)
    FF_LIBRARY_SYMBOL(sqlite3_data_count)
    FF_LIBRARY_SYMBOL(sqlite3_column_int)
    FF_LIBRARY_SYMBOL(sqlite3_column_text)
    FF_LIBRARY_SYMBOL(sqlite3_finalize)
    FF_LIBRARY_SYMBOL(sqlite3_close)

    bool inited;
} SQLiteData;

static const SQLiteData* getSQLiteData(void) {
    static SQLiteData data;

    if (!data.inited) {
        data.inited = true;
        FF_LIBRARY_LOAD(libsqlite, nullptr, "libsqlite3" FF_LIBRARY_EXTENSION, 1);
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_open_v2, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_prepare_v2, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_step, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_data_count, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_column_int, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_column_text, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_finalize, nullptr)
        FF_LIBRARY_LOAD_SYMBOL_VAR(libsqlite, data, sqlite3_close, nullptr)
        libsqlite = nullptr;
    }

    if (!data.ffsqlite3_close) {
        return nullptr;
    }

    return &data;
}

typedef struct FFSQLite3Bundle {
    const SQLiteData* data;
    sqlite3* db;
    sqlite3_stmt* stmt;
} FFSQLite3Bundle;
static void destroySQLite3Bundle(FFSQLite3Bundle* bundle) {
    if (!bundle->data) {
        return;
    }
    if (bundle->stmt) {
        bundle->data->ffsqlite3_finalize(bundle->stmt);
        bundle->stmt = nullptr;
    }
    if (bundle->db) {
        bundle->data->ffsqlite3_close(bundle->db);
        bundle->db = nullptr;
    }
}

static bool prepareSQLite3Statement(const char* dbPath, const char* query, FFSQLite3Bundle* bundle) {
    if (!ffPathExists(dbPath, FF_PATHTYPE_FILE)) {
        return false;
    }

    const SQLiteData* data = bundle->data = getSQLiteData();
    if (data == nullptr) {
        FF_DEBUG("Failed to load SQLite3 library");
        return false;
    }

    // Read-only WAL databases may require a -shm or lock file during prepare, which is not
    // possible when the database directory is not writable. immutable=1 avoids those files.
    FF_STRBUF_AUTO_DESTROY pathImmutable = ffStrbufCreateStatic("file:");
    ffStrbufAppendS(&pathImmutable, dbPath);
    ffStrbufAppendS(&pathImmutable, "?immutable=1");

    int ret = data->ffsqlite3_open_v2(pathImmutable.chars, &bundle->db, SQLITE_OPEN_READONLY | SQLITE_OPEN_NOMUTEX | SQLITE_OPEN_URI, nullptr);
    if (ret != SQLITE_OK) {
        FF_DEBUG("Failed to open SQLite3 database: %s (%d)", dbPath, ret);
        return false;
    }

    ret = data->ffsqlite3_prepare_v2(bundle->db, query, (int) strlen(query), &bundle->stmt, nullptr);
    if (ret != SQLITE_OK) {
        FF_DEBUG("Failed to prepare SQLite3 statement: %s (%d)", query, ret);
        return false;
    }

    ret = data->ffsqlite3_step(bundle->stmt);
    if (ret != SQLITE_ROW) {
        FF_DEBUG("Failed to step SQLite3 statement: %s (%d)", query, ret);
        return false;
    }

    ret = data->ffsqlite3_data_count(bundle->stmt);
    if (ret < 1) {
        FF_DEBUG("No data returned for SQLite3 statement: %s", query);
        return false;
    }

    return true;
}

int ffSettingsGetSQLite3Int(const char* dbPath, const char* query) {
    [[gnu::cleanup(destroySQLite3Bundle)]] FFSQLite3Bundle bundle = {};
    if (!prepareSQLite3Statement(dbPath, query, &bundle)) {
        return 0;
    }

    return bundle.data->ffsqlite3_column_int(bundle.stmt, 0);
}

bool ffSettingsGetSQLite3String(const char* dbPath, const char* query, FFstrbuf* result) {
    [[gnu::cleanup(destroySQLite3Bundle)]] FFSQLite3Bundle bundle = {};
    if (!prepareSQLite3Statement(dbPath, query, &bundle)) {
        return false;
    }

    ffStrbufSetS(result, (const char*) bundle.data->ffsqlite3_column_text(bundle.stmt, 0));

    return true;
}
#else  // FF_HAVE_SQLITE3
int ffSettingsGetSQLite3Int(const char*, const char*) {
    return 0;
}
bool ffSettingsGetSQLite3String(const char*, const char*, FFstrbuf*) {
    return false;
}
#endif // FF_HAVE_SQLITE3

#ifdef __ANDROID__
    #include <sys/system_properties.h>
bool ffSettingsGetAndroidProperty(const char* propName, FFstrbuf* result) {
    ffStrbufEnsureFree(result, PROP_VALUE_MAX);
    int len = __system_property_get(propName, result->chars + result->length);
    if (len <= 0) {
        return false;
    }
    result->length += (uint32_t) len;
    result->chars[result->length] = '\0';
    return true;
}
#elif defined(__FreeBSD__)
    #include <kenv.h>
bool ffSettingsGetFreeBSDKenv(const char* propName, FFstrbuf* result) {
    // https://wiki.ghostbsd.org/index.php/Kenv
    ffStrbufEnsureFree(result, KENV_MVALLEN);
    int len = kenv(KENV_GET, propName, result->chars + result->length, KENV_MVALLEN);
    if (len <= 1) {
        return false; // number of bytes copied, including NUL terminator
    }
    result->length += (uint32_t) len - 1;
    return true;
}
#elif defined(__OHOS__)
#ifndef FF_DISABLE_DLOPEN
typedef int (*FFOHOSGetParameterFn)(const char* key, const char* def, char* value, uint32_t len);

static FFOHOSGetParameterFn getOHOSGetParameter(void) {
    static FFOHOSGetParameterFn getParameter = nullptr;
    static bool initialized = false;
    if (!initialized) {
        initialized = true;
        // The parameter service is an internal system library absent from the NDK sysroot, so it
        // cannot be linked directly. Do not unload it: unloading after use crashes at process exit.
        void* begetutil = ffLibraryLoadSingle("libbegetutil.z.so", -1);
        if (!begetutil)
            begetutil = ffLibraryLoadSingle("libparameter.so", -1);
        if (begetutil)
            getParameter = (FFOHOSGetParameterFn) dlsym(begetutil, "GetParameter");
    }
    return getParameter;
}

bool ffSettingsGetOHOSParameter(const char* key, FFstrbuf* result) {
    FFOHOSGetParameterFn getParameter = getOHOSGetParameter();
    if (!getParameter)
        return false;

    char value[256];
    int len = getParameter(key, "", value, sizeof(value));
    if (len <= 0)
        return false;

    uint32_t copyLen = (uint32_t) len;
    if (copyLen >= sizeof(value))
        copyLen = (uint32_t) (sizeof(value) - 1);
    ffStrbufAppendNS(result, copyLen, value);
    return true;
}
#else
bool ffSettingsGetOHOSParameter(const char* key, FFstrbuf* result) {
    FF_UNUSED(key, result);
    return false;
}
#endif
#endif

#ifdef FF_HAVE_EET
    #pragma GCC diagnostic push
    #pragma GCC diagnostic ignored "-Wconversion"
    #pragma GCC diagnostic ignored "-Wsign-conversion"
    #pragma GCC diagnostic ignored "-Wfloat-conversion"
    #include <Eet.h>
    #pragma GCC diagnostic pop

typedef struct E_Font_Default {
    char* text_class;
    char* font;
    int size;
} E_Font_Default;

typedef struct E_Config {
    char* theme_default_border_style;
    char* icon_theme;
    int use_e_cursor;
    int cursor_size;
    char* desktop_default_background;
    Eina_List* font_defaults;
} E_Config; // Must be the same name as the top level struct in e.cfg

    #define FF_EET_EINA_FILE_DATA_DESCRIPTOR_CLASS_SET(klass, type) \
        (ffeet_eina_file_data_descriptor_class_set(klass, sizeof(*(klass)), #type, sizeof(type)))
    #define FF_EET_DATA_DESCRIPTOR_ADD_BASIC(edd, struct_type, member, type)                                                                                 \
        do {                                                                                                                                                 \
            struct_type ___ett;                                                                                                                              \
            ffeet_data_descriptor_element_add(edd, #member, type, EET_G_UNKNOWN, (char*) (&(___ett.member)) - (char*) (&(___ett)), 0, /* 0,  */ nullptr, nullptr); \
        } while (0)
    #define FF_EET_DATA_DESCRIPTOR_ADD_LIST(edd, struct_type, member, subtype)                                                                                       \
        do {                                                                                                                                                         \
            struct_type ___ett;                                                                                                                                      \
            ffeet_data_descriptor_element_add(edd, #member, EET_T_UNKNOW, EET_G_LIST, (char*) (&(___ett.member)) - (char*) (&(___ett)), 0, /* 0,  */ nullptr, subtype); \
        } while (0)

bool ffSettingsGetEnlightenmentProperty(ffEnlightenmentSettings* result) {
    FF_LIBRARY_LOAD(libeet, false, "libeet" FF_LIBRARY_EXTENSION, 1);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_init, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_open, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_data_descriptor_file_new, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_data_read, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_close, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_shutdown, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_data_descriptor_free, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_eina_file_data_descriptor_class_set, false);
    FF_LIBRARY_LOAD_SYMBOL(libeet, eet_data_descriptor_element_add, false);

    if (ffeet_init() == 0) {
        return false;
    }

    FF_STRBUF_AUTO_DESTROY fileName = ffStrbufCreateCopy(&instance.state.platform.homeDir);
    ffStrbufAppendS(&fileName, ".e/e/config/standard/e.cfg");

    Eet_File* ef = ffeet_open(fileName.chars, EET_FILE_MODE_READ);
    if (!ef) {
        ffeet_shutdown();
        return false;
    }

    Eet_Data_Descriptor_Class fontDdc;
    FF_EET_EINA_FILE_DATA_DESCRIPTOR_CLASS_SET(&fontDdc, E_Font_Default);
    Eet_Data_Descriptor* fontDdd = ffeet_data_descriptor_file_new(&fontDdc);
    if (!fontDdd) {
        ffeet_close(ef);
        ffeet_shutdown();
        return false;
    }
    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(fontDdd, E_Font_Default, text_class, EET_T_STRING);
    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(fontDdd, E_Font_Default, font, EET_T_STRING);
    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(fontDdd, E_Font_Default, size, EET_T_INT);

    Eet_Data_Descriptor_Class eddc;
    FF_EET_EINA_FILE_DATA_DESCRIPTOR_CLASS_SET(&eddc, E_Config);
    Eet_Data_Descriptor* edd = ffeet_data_descriptor_file_new(&eddc);
    if (!edd) {
        ffeet_data_descriptor_free(fontDdd);
        ffeet_close(ef);
        ffeet_shutdown();
        return false;
    }

    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(edd, E_Config, theme_default_border_style, EET_T_STRING);
    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(edd, E_Config, icon_theme, EET_T_STRING);
    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(edd, E_Config, use_e_cursor, EET_T_INT);
    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(edd, E_Config, cursor_size, EET_T_INT);
    FF_EET_DATA_DESCRIPTOR_ADD_BASIC(edd, E_Config, desktop_default_background, EET_T_STRING);
    FF_EET_DATA_DESCRIPTOR_ADD_LIST(edd, E_Config, font_defaults, fontDdd);

    E_Config* parsed = ffeet_data_read(ef, edd, "config");

    if (parsed) {
        // TODO: find a better method to get the main theme name
        result->theme = parsed->theme_default_border_style;
        result->icon_theme = parsed->icon_theme;
        result->use_e_cursor = !!parsed->use_e_cursor;
        result->cursor_size = parsed->cursor_size;
        result->desktop_default_background = parsed->desktop_default_background;

        E_Font_Default* firstFont = eina_list_data_get(parsed->font_defaults);
        if (firstFont) {
            result->font = firstFont->font;
        }
    }

    ffeet_close(ef);
    ffeet_data_descriptor_free(edd);
    ffeet_data_descriptor_free(fontDdd);
    if (!parsed) {
        // We don't shutdown eet so that `result->*` are not freed
        ffeet_shutdown();
    }

    return !!parsed;
}
#else
bool ffSettingsGetEnlightenmentProperty([[maybe_unused]] ffEnlightenmentSettings* result) {
    return false;
}
#endif
