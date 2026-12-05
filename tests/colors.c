#include "common/jsonconfig.h"
#include "common/textModifier.h"
#include "modules/colors/colors.h"
#include "fastfetch.h"

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

// Generates the JSON config of `options` (what a full `--gen-config` writes) and returns its `symbol` value
static const char* generateSymbol(FFColorsOptions* options, yyjson_mut_doc* doc) {
    yyjson_mut_val* module = yyjson_mut_obj(doc);
    ffColorsModuleInfo.generateJsonConfig(options, doc, module);
    return yyjson_mut_get_str(yyjson_mut_obj_get(module, "symbol"));
}

static void verifySymbol(FFColorsSymbol symbol, const char* expected, int lineNo) {
    yyjson_mut_doc* doc = yyjson_mut_doc_new(nullptr);

    FFColorsOptions options;
    ffInitColorsOptions(&options);
    options.symbol = symbol;

    const char* generated = generateSymbol(&options, doc);
    if (generated == nullptr || strcmp(generated, expected) != 0) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] generated symbol: expected \"%s\", got \"%s\"\n" FASTFETCH_TEXT_MODIFIER_RESET,
            lineNo, expected, generated ? generated : "(null)");
        exit(1);
    }

    // Reading the generated value back must give the same symbol
    char json[64];
    snprintf(json, sizeof(json), "{\"symbol\":\"%s\"}", generated);
    yyjson_doc* parsed = yyjson_read(json, strlen(json), 0);
    FFColorsOptions reparsed;
    ffInitColorsOptions(&reparsed);
    reparsed.symbol = symbol == FF_COLORS_SYMBOL_BLOCK ? FF_COLORS_SYMBOL_STAR : FF_COLORS_SYMBOL_BLOCK;
    ffColorsModuleInfo.parseJsonObject(&reparsed, yyjson_doc_get_root(parsed));
    if (reparsed.symbol != symbol) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] \"%s\" was read back as symbol %d, expected %d\n" FASTFETCH_TEXT_MODIFIER_RESET,
            lineNo, generated, (int) reparsed.symbol, (int) symbol);
        exit(1);
    }

    yyjson_doc_free(parsed);
    ffDestroyColorsOptions(&reparsed);
    ffDestroyColorsOptions(&options);
    yyjson_mut_doc_free(doc);
}

#define VERIFY_SYMBOL(symbol, expected) verifySymbol((symbol), (expected), __LINE__)

int main(void) {
    // The default symbol must be written as it is, so a generated config prints the same as no config
    {
        yyjson_mut_doc* doc = yyjson_mut_doc_new(nullptr);
        FFColorsOptions options;
        ffInitColorsOptions(&options);
        const char* generated = generateSymbol(&options, doc);
        if (generated == nullptr || strcmp(generated, "background") != 0) {
            fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] default symbol: expected \"background\", got \"%s\"\n" FASTFETCH_TEXT_MODIFIER_RESET,
                __LINE__, generated ? generated : "(null)");
            exit(1);
        }
        ffDestroyColorsOptions(&options);
        yyjson_mut_doc_free(doc);
    }

    VERIFY_SYMBOL(FF_COLORS_SYMBOL_BLOCK, "block");
    VERIFY_SYMBOL(FF_COLORS_SYMBOL_BACKGROUND, "background");
    VERIFY_SYMBOL(FF_COLORS_SYMBOL_CIRCLE, "circle");
    VERIFY_SYMBOL(FF_COLORS_SYMBOL_DIAMOND, "diamond");
    VERIFY_SYMBOL(FF_COLORS_SYMBOL_SQUARE, "square");
    VERIFY_SYMBOL(FF_COLORS_SYMBOL_TRIANGLE, "triangle");
    VERIFY_SYMBOL(FF_COLORS_SYMBOL_STAR, "star");

    // Success
    puts("\033[32mAll tests passed!" FASTFETCH_TEXT_MODIFIER_RESET);
    return 0;
}
