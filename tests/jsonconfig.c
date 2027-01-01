#include "common/jsonconfig.h"
#include "common/textModifier.h"
#include "options/display.h"
#include <stdlib.h>

static void verifyEnum(const char* json, bool expectOk, int expected, int lineNo) {
    yyjson_doc* doc = yyjson_read(json, strlen(json), 0);
    FFKeyValuePair pairs[] = { { "neg", -1 }, { "zero", 0 }, { "one", 1 }, {} };
    int out = -99;
    const char* err = doc ? ffJsonConfigParseEnum(yyjson_doc_get_root(doc), &out, pairs) : "invalid JSON";
    yyjson_doc_free(doc);
    if (!doc || (expectOk ? (err != nullptr || out != expected) : (err == nullptr))) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] enum %s: err=\"%s\" out=%d\n" FASTFETCH_TEXT_MODIFIER_RESET, lineNo, json, err ? err : "(none)", out);
        exit(1);
    }
}

static void verifyDisplay(const char* json, bool expectOk, int8_t frac, int8_t freq, int lineNo) {
    yyjson_doc* doc = yyjson_read(json, strlen(json), 0);
    FFOptionsDisplay opts;
    ffOptionsInitDisplay(&opts);
    const char* err = doc ? ffOptionsParseDisplayJsonConfig(&opts, yyjson_doc_get_root(doc), &(yyjson_val*) {}) : "invalid JSON";
    bool ok = doc && (expectOk ? (err == nullptr && opts.fractionNdigits == frac && opts.freqNdigits == freq) : (err != nullptr));
    ffOptionsDestroyDisplay(&opts);
    yyjson_doc_free(doc);
    if (!ok) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] display %s: err=\"%s\"\n" FASTFETCH_TEXT_MODIFIER_RESET, lineNo, json, err ? err : "(none)");
        exit(1);
    }
}

#define VERIFY_ENUM(json, ok, want) verifyEnum((json), (ok), (want), __LINE__)
#define VERIFY_DISPLAY(json, ok, frac, freq) verifyDisplay((json), (ok), (frac), (freq), __LINE__)

int main(void) {
    VERIFY_ENUM("-1", true, -1);
    VERIFY_ENUM("\"one\"", true, 1);
    VERIFY_ENUM("4294967297", false, 0);
    VERIFY_ENUM("-4294967295", false, 0);
    VERIFY_ENUM("18446744073709551615", false, 0);
    VERIFY_DISPLAY("{\"display\":{\"fraction\":{\"ndigits\":-1},\"freq\":{\"ndigits\":9}}}", true, -1, 9);
    VERIFY_DISPLAY("{\"display\":{\"fraction\":{\"ndigits\":4294967296}}}", false, 0, 0);
    VERIFY_DISPLAY("{\"display\":{\"freq\":{\"ndigits\":4294967296}}}", false, 0, 0);
    puts("\033[32mAll tests passed!" FASTFETCH_TEXT_MODIFIER_RESET);
}
