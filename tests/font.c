#include "common/font.h"
#include "common/textModifier.h"
#include "fastfetch.h"

#include <stdlib.h>

static void verify(void (*init)(FFfont*, const char*), const char* data, const char* size, const char* pretty, int lineNo) {
    FFfont font;
    init(&font, data);

    if (!ffStrbufEqualS(&font.size, size) || !ffStrbufEqualS(&font.pretty, pretty)) {
        fprintf(stderr, FASTFETCH_TEXT_MODIFIER_ERROR "[%d] \"%s\": expected \"%s\" / \"%s\", got \"%s\" / \"%s\"\n" FASTFETCH_TEXT_MODIFIER_RESET, lineNo, data, size, pretty, font.size.chars, font.pretty.chars);
        exit(1);
    }

    ffFontDestroy(&font);
}

#define VERIFY_QT(data, size, pretty) verify(ffFontInitQt, (data), (size), (pretty), __LINE__)
#define VERIFY_PANGO(data, size, pretty) verify(ffFontInitPango, (data), (size), (pretty), __LINE__)

int main(void) {
    // The long strings are the output of `QFont::toString()`

    // Qt 5
    VERIFY_QT("Hack,11,-1,5,50,0,0,0,0,0", "11", "Hack (11pt)");
    VERIFY_QT("Hack,10.5,-1,5,75,0,0,0,0,0,Bold", "10.5", "Hack (10.5pt, Bold)");
    VERIFY_QT("Hack,-1,15,5,75,0,0,0,0,0,Bold", "15px", "Hack (15px, Bold)");

    // Qt 6
    VERIFY_QT("Hack,11,-1,5,400,0,0,0,0,0,0,0,0,0,0,1", "11", "Hack (11pt)");
    VERIFY_QT("Hack,11,-1,5,700,0,0,0,0,0,0,0,0,0,0,1,Bold Italic", "11", "Hack (11pt, Bold, Italic)");

    // Qt 6.11+: the style name is followed by font features and variable axes
    VERIFY_QT("Hack,11,-1,5,400,0,0,0,0,0,0,0,0,0,0,1,,0,0", "11", "Hack (11pt)");
    VERIFY_QT("Hack,-1,15,5,400,0,0,0,0,0,0,0,0,0,0,1,,0,0", "15px", "Hack (15px)");
    VERIFY_QT("Noto Sans,-1,13,5,400,0,0,0,0,0,0,0,0,0,0,1,Bold Italic,0,0", "13px", "Noto Sans (13px, Bold, Italic)");
    VERIFY_QT("Hack,11,-1,5,400,0,0,0,0,0,0,0,0,0,0,1,Semi Bold,2,ss01=2,zero=1,0", "11", "Hack (11pt, Semi, Bold)");
    VERIFY_QT("Hack,11,-1,5,700,0,0,0,0,0,0,0,0,0,0,1,,0,1,wght=350.5", "11", "Hack (11pt)");

    // Shortened strings
    VERIFY_QT("", "", "");
    VERIFY_QT("Hack", "", "Hack");
    VERIFY_QT("Noto Sans, 10", "10", "Noto Sans (10pt)");
    VERIFY_QT("Hack,-1,", "", "Hack");

    // Pango
    VERIFY_PANGO("Sans 12", "12", "Sans (12pt)");
    VERIFY_PANGO("Sans 12px", "12px", "Sans (12px)");
    VERIFY_PANGO("Noto Sans Bold 13.5px", "13.5px", "Noto Sans (13.5px, Bold)");
    VERIFY_PANGO("Cantarell", "", "Cantarell");

    // Pango writes a comma after the family if its last word looks like a style or a size
    VERIFY_PANGO("Times New Roman, 12", "12", "Times New Roman (12pt)");
    VERIFY_PANGO("Arial Black, Bold 11", "11", "Arial Black (11pt, Bold)");
    VERIFY_PANGO("Fira Sans Light, Medium 11", "11", "Fira Sans Light (11pt, Medium)");
    VERIFY_PANGO("Fira Sans Light, Heavy Italic 11", "11", "Fira Sans Light (11pt, Heavy, Italic)");
    VERIFY_PANGO("Exo 2,", "", "Exo 2");
    VERIFY_PANGO("Noto Sans,  10", "10", "Noto Sans (10pt)");
    VERIFY_PANGO("Fira Sans Light, 10 @wght=200,wdth=90", "10", "Fira Sans Light (10pt)");
    VERIFY_PANGO("Arial Black,Noto Sans,Hack Bold 11", "11", "Arial Black, Noto Sans, Hack (11pt, Bold)");
    VERIFY_PANGO("Bold 12", "12", "default (12pt, Bold)");

    // Only whole words after the family are styles
    VERIFY_PANGO("HeavyData Nerd Font 12", "12", "HeavyData Nerd Font (12pt)");
    VERIFY_PANGO("Black Ops One 12", "12", "Black Ops One (12pt)");
    VERIFY_PANGO("Black Ops One Bold 12", "12", "Black Ops One (12pt, Bold)");
    VERIFY_PANGO("Ultra Italic 12", "12", "Ultra (12pt, Italic)");
    VERIFY_PANGO("Noto Sans Semi-Bold 12", "12", "Noto Sans (12pt, SemiBold)");
    VERIFY_PANGO("Noto Sans semibold Extra-Condensed 12", "12", "Noto Sans (12pt, semibold, ExtraCondensed)");
    VERIFY_PANGO("Noto Sans Italic Small-Caps Bold 12", "12", "Noto Sans (12pt, Italic, SmallCaps, Bold)");

    // A last word that only starts like a number isn't a size
    VERIFY_PANGO("NanumGothicCoding", "", "NanumGothicCoding");
    VERIFY_PANGO("0xProto", "", "0xProto");

    // Pango variations and features follow the optional size.
    VERIFY_PANGO("Cantarell Italic Light 15 @wght=200 #tnum=1", "15", "Cantarell (15pt, Italic, Light)");
    VERIFY_PANGO("Noto Sans 13.5px @wght=500,wdth=90", "13.5px", "Noto Sans (13.5px)");
    VERIFY_PANGO("Monospace 12 #liga=0,tnum", "12", "Monospace (12pt)");
    VERIFY_PANGO("Cantarell Bold @wght=700", "", "Cantarell (Bold)");
    VERIFY_PANGO("Family #1 12", "12", "Family #1 (12pt)");

    // Success
    puts("\033[32mAll tests passed!" FASTFETCH_TEXT_MODIFIER_RESET);
}
