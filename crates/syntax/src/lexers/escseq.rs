//! Lexer for terminal escape sequences.
//!
//! Port of Lexilla's `lexers/LexEscSeq.cxx`: whole-line colourising of
//! `ESC [` control sequence introducers. Sequences terminated by `m` are
//! styled as identifiers and, with `lexer.escseq.colour.text`, set the
//! style of the following text from the SGR parameters (the full
//! fore/back/bold style matrix); `K` sequences are identifiers, anything
//! else unknown, and unterminated sequences are unknown to the line end.

use crate::alloc_compat::*;
use crate::character_category::LexicalClass;
use crate::constants::*;
use crate::document::Document;
use crate::lex_accessor::{LexAccessor, SciPosition};
use crate::lexer_module::{Lexer5, LexerModule};
use crate::option_set::{OptionSet, set_option_value_bool};

const LEXICAL_CLASSES: &[LexicalClass] = &[
    // Lexer escseq SCLEX_ESCSEQ SCE_ESCSEQ_
    LexicalClass {
        value: 0,
        name: "SCE_ESCSEQ_DEFAULT",
        tags: "default",
        description: "Default",
    },
    LexicalClass {
        value: 1,
        name: "SCE_ESCSEQ_BLACK_DEFAULT",
        tags: "default",
        description: "Black Default",
    },
    LexicalClass {
        value: 2,
        name: "SCE_ESCSEQ_RED_DEFAULT",
        tags: "default",
        description: "Red Default",
    },
    LexicalClass {
        value: 3,
        name: "SCE_ESCSEQ_GREEN_DEFAULT",
        tags: "default",
        description: "Green Default",
    },
    LexicalClass {
        value: 4,
        name: "SCE_ESCSEQ_YELLOW_DEFAULT",
        tags: "default",
        description: "Yellow Default",
    },
    LexicalClass {
        value: 5,
        name: "SCE_ESCSEQ_BLUE_DEFAULT",
        tags: "default",
        description: "Blue Default",
    },
    LexicalClass {
        value: 6,
        name: "SCE_ESCSEQ_MAGENTA_DEFAULT",
        tags: "default",
        description: "Magenta Default",
    },
    LexicalClass {
        value: 7,
        name: "SCE_ESCSEQ_CYAN_DEFAULT",
        tags: "default",
        description: "Cyan Default",
    },
    LexicalClass {
        value: 8,
        name: "SCE_ESCSEQ_WHITE_DEFAULT",
        tags: "default",
        description: "White Default",
    },
    LexicalClass {
        value: 9,
        name: "SCE_ESCSEQ_DEFAULT_BLACK",
        tags: "default",
        description: "Default Black",
    },
    LexicalClass {
        value: 10,
        name: "SCE_ESCSEQ_BLACK_BLACK",
        tags: "default",
        description: "Black Black",
    },
    LexicalClass {
        value: 11,
        name: "SCE_ESCSEQ_RED_BLACK",
        tags: "default",
        description: "Red Black",
    },
    LexicalClass {
        value: 12,
        name: "SCE_ESCSEQ_GREEN_BLACK",
        tags: "default",
        description: "Green Black",
    },
    LexicalClass {
        value: 13,
        name: "SCE_ESCSEQ_YELLOW_BLACK",
        tags: "default",
        description: "Yellow Black",
    },
    LexicalClass {
        value: 14,
        name: "SCE_ESCSEQ_BLUE_BLACK",
        tags: "default",
        description: "Blue Black",
    },
    LexicalClass {
        value: 15,
        name: "SCE_ESCSEQ_MAGENTA_BLACK",
        tags: "default",
        description: "Magenta Black",
    },
    LexicalClass {
        value: 16,
        name: "SCE_ESCSEQ_CYAN_BLACK",
        tags: "default",
        description: "Cyan Black",
    },
    LexicalClass {
        value: 17,
        name: "SCE_ESCSEQ_WHITE_BLACK",
        tags: "default",
        description: "White Black",
    },
    LexicalClass {
        value: 18,
        name: "SCE_ESCSEQ_DEFAULT_RED",
        tags: "default",
        description: "Default Red",
    },
    LexicalClass {
        value: 19,
        name: "SCE_ESCSEQ_BLACK_RED",
        tags: "default",
        description: "Black Red",
    },
    LexicalClass {
        value: 20,
        name: "SCE_ESCSEQ_RED_RED",
        tags: "default",
        description: "Red Red",
    },
    LexicalClass {
        value: 21,
        name: "SCE_ESCSEQ_GREEN_RED",
        tags: "default",
        description: "Green Red",
    },
    LexicalClass {
        value: 22,
        name: "SCE_ESCSEQ_YELLOW_RED",
        tags: "default",
        description: "Yellow Red",
    },
    LexicalClass {
        value: 23,
        name: "SCE_ESCSEQ_BLUE_RED",
        tags: "default",
        description: "Blue Red",
    },
    LexicalClass {
        value: 24,
        name: "SCE_ESCSEQ_MAGENTA_RED",
        tags: "default",
        description: "Magenta Red",
    },
    LexicalClass {
        value: 25,
        name: "SCE_ESCSEQ_CYAN_RED",
        tags: "default",
        description: "Cyan Red",
    },
    LexicalClass {
        value: 26,
        name: "SCE_ESCSEQ_WHITE_RED",
        tags: "default",
        description: "White Red",
    },
    LexicalClass {
        value: 27,
        name: "SCE_ESCSEQ_DEFAULT_GREEN",
        tags: "default",
        description: "Default Green",
    },
    LexicalClass {
        value: 28,
        name: "SCE_ESCSEQ_BLACK_GREEN",
        tags: "default",
        description: "Black Green",
    },
    LexicalClass {
        value: 29,
        name: "SCE_ESCSEQ_RED_GREEN",
        tags: "default",
        description: "Red Green",
    },
    LexicalClass {
        value: 30,
        name: "SCE_ESCSEQ_GREEN_GREEN",
        tags: "default",
        description: "Green Green",
    },
    LexicalClass {
        value: 31,
        name: "",
        tags: "unused",
        description: "",
    },
    LexicalClass {
        value: 32,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 33,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 34,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 35,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 36,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 37,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 38,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 39,
        name: "",
        tags: "predefined",
        description: "",
    },
    LexicalClass {
        value: 40,
        name: "SCE_ESCSEQ_YELLOW_GREEN",
        tags: "default",
        description: "Yellow Green",
    },
    LexicalClass {
        value: 41,
        name: "SCE_ESCSEQ_BLUE_GREEN",
        tags: "default",
        description: "Blue Green",
    },
    LexicalClass {
        value: 42,
        name: "SCE_ESCSEQ_MAGENTA_GREEN",
        tags: "default",
        description: "Magenta Green",
    },
    LexicalClass {
        value: 43,
        name: "SCE_ESCSEQ_CYAN_GREEN",
        tags: "default",
        description: "Cyan Green",
    },
    LexicalClass {
        value: 44,
        name: "SCE_ESCSEQ_WHITE_GREEN",
        tags: "default",
        description: "White Green",
    },
    LexicalClass {
        value: 45,
        name: "SCE_ESCSEQ_DEFAULT_YELLOW",
        tags: "default",
        description: "Default Yellow",
    },
    LexicalClass {
        value: 46,
        name: "SCE_ESCSEQ_BLACK_YELLOW",
        tags: "default",
        description: "Black Yellow",
    },
    LexicalClass {
        value: 47,
        name: "SCE_ESCSEQ_RED_YELLOW",
        tags: "default",
        description: "Red Yellow",
    },
    LexicalClass {
        value: 48,
        name: "SCE_ESCSEQ_GREEN_YELLOW",
        tags: "default",
        description: "Green Yellow",
    },
    LexicalClass {
        value: 49,
        name: "SCE_ESCSEQ_YELLOW_YELLOW",
        tags: "default",
        description: "Yellow Yellow",
    },
    LexicalClass {
        value: 50,
        name: "SCE_ESCSEQ_BLUE_YELLOW",
        tags: "default",
        description: "Blue Yellow",
    },
    LexicalClass {
        value: 51,
        name: "SCE_ESCSEQ_MAGENTA_YELLOW",
        tags: "default",
        description: "Magenta Yellow",
    },
    LexicalClass {
        value: 52,
        name: "SCE_ESCSEQ_CYAN_YELLOW",
        tags: "default",
        description: "Cyan Yellow",
    },
    LexicalClass {
        value: 53,
        name: "SCE_ESCSEQ_WHITE_YELLOW",
        tags: "default",
        description: "White Yellow",
    },
    LexicalClass {
        value: 54,
        name: "SCE_ESCSEQ_DEFAULT_BLUE",
        tags: "default",
        description: "Default Blue",
    },
    LexicalClass {
        value: 55,
        name: "SCE_ESCSEQ_BLACK_BLUE",
        tags: "default",
        description: "Black Blue",
    },
    LexicalClass {
        value: 56,
        name: "SCE_ESCSEQ_RED_BLUE",
        tags: "default",
        description: "Red Blue",
    },
    LexicalClass {
        value: 57,
        name: "SCE_ESCSEQ_GREEN_BLUE",
        tags: "default",
        description: "Green Blue",
    },
    LexicalClass {
        value: 58,
        name: "SCE_ESCSEQ_YELLOW_BLUE",
        tags: "default",
        description: "Yellow Blue",
    },
    LexicalClass {
        value: 59,
        name: "SCE_ESCSEQ_BLUE_BLUE",
        tags: "default",
        description: "Blue Blue",
    },
    LexicalClass {
        value: 60,
        name: "SCE_ESCSEQ_MAGENTA_BLUE",
        tags: "default",
        description: "Magenta Blue",
    },
    LexicalClass {
        value: 61,
        name: "SCE_ESCSEQ_CYAN_BLUE",
        tags: "default",
        description: "Cyan Blue",
    },
    LexicalClass {
        value: 62,
        name: "SCE_ESCSEQ_WHITE_BLUE",
        tags: "default",
        description: "White Blue",
    },
    LexicalClass {
        value: 63,
        name: "SCE_ESCSEQ_DEFAULT_MAGENTA",
        tags: "default",
        description: "Default Magenta",
    },
    LexicalClass {
        value: 64,
        name: "SCE_ESCSEQ_BLACK_MAGENTA",
        tags: "default",
        description: "Black Magenta",
    },
    LexicalClass {
        value: 65,
        name: "SCE_ESCSEQ_RED_MAGENTA",
        tags: "default",
        description: "Red Magenta",
    },
    LexicalClass {
        value: 66,
        name: "SCE_ESCSEQ_GREEN_MAGENTA",
        tags: "default",
        description: "Green Magenta",
    },
    LexicalClass {
        value: 67,
        name: "SCE_ESCSEQ_YELLOW_MAGENTA",
        tags: "default",
        description: "Yellow Magenta",
    },
    LexicalClass {
        value: 68,
        name: "SCE_ESCSEQ_BLUE_MAGENTA",
        tags: "default",
        description: "Blue Magenta",
    },
    LexicalClass {
        value: 69,
        name: "SCE_ESCSEQ_MAGENTA_MAGENTA",
        tags: "default",
        description: "Magenta Magenta",
    },
    LexicalClass {
        value: 70,
        name: "SCE_ESCSEQ_CYAN_MAGENTA",
        tags: "default",
        description: "Cyan Magenta",
    },
    LexicalClass {
        value: 71,
        name: "SCE_ESCSEQ_WHITE_MAGENTA",
        tags: "default",
        description: "White Magenta",
    },
    LexicalClass {
        value: 72,
        name: "SCE_ESCSEQ_DEFAULT_CYAN",
        tags: "default",
        description: "Default Cyan",
    },
    LexicalClass {
        value: 73,
        name: "SCE_ESCSEQ_BLACK_CYAN",
        tags: "default",
        description: "Black Cyan",
    },
    LexicalClass {
        value: 74,
        name: "SCE_ESCSEQ_RED_CYAN",
        tags: "default",
        description: "Red Cyan",
    },
    LexicalClass {
        value: 75,
        name: "SCE_ESCSEQ_GREEN_CYAN",
        tags: "default",
        description: "Green Cyan",
    },
    LexicalClass {
        value: 76,
        name: "SCE_ESCSEQ_YELLOW_CYAN",
        tags: "default",
        description: "Yellow Cyan",
    },
    LexicalClass {
        value: 77,
        name: "SCE_ESCSEQ_BLUE_CYAN",
        tags: "default",
        description: "Blue Cyan",
    },
    LexicalClass {
        value: 78,
        name: "SCE_ESCSEQ_MAGENTA_CYAN",
        tags: "default",
        description: "Magenta Cyan",
    },
    LexicalClass {
        value: 79,
        name: "SCE_ESCSEQ_CYAN_CYAN",
        tags: "default",
        description: "Cyan Cyan",
    },
    LexicalClass {
        value: 80,
        name: "SCE_ESCSEQ_WHITE_CYAN",
        tags: "default",
        description: "White Cyan",
    },
    LexicalClass {
        value: 81,
        name: "SCE_ESCSEQ_DEFAULT_WHITE",
        tags: "default",
        description: "Default White",
    },
    LexicalClass {
        value: 82,
        name: "SCE_ESCSEQ_BLACK_WHITE",
        tags: "default",
        description: "Black White",
    },
    LexicalClass {
        value: 83,
        name: "SCE_ESCSEQ_RED_WHITE",
        tags: "default",
        description: "Red White",
    },
    LexicalClass {
        value: 84,
        name: "SCE_ESCSEQ_GREEN_WHITE",
        tags: "default",
        description: "Green White",
    },
    LexicalClass {
        value: 85,
        name: "SCE_ESCSEQ_YELLOW_WHITE",
        tags: "default",
        description: "Yellow White",
    },
    LexicalClass {
        value: 86,
        name: "SCE_ESCSEQ_BLUE_WHITE",
        tags: "default",
        description: "Blue White",
    },
    LexicalClass {
        value: 87,
        name: "SCE_ESCSEQ_MAGENTA_WHITE",
        tags: "default",
        description: "Magenta White",
    },
    LexicalClass {
        value: 88,
        name: "SCE_ESCSEQ_CYAN_WHITE",
        tags: "default",
        description: "Cyan White",
    },
    LexicalClass {
        value: 89,
        name: "SCE_ESCSEQ_WHITE_WHITE",
        tags: "default",
        description: "White White",
    },
    LexicalClass {
        value: 90,
        name: "SCE_ESCSEQ_BOLD_DEFAULT",
        tags: "default",
        description: "Bold Default",
    },
    LexicalClass {
        value: 91,
        name: "SCE_ESCSEQ_BOLD_BLACK_DEFAULT",
        tags: "default",
        description: "Bold Black Default",
    },
    LexicalClass {
        value: 92,
        name: "SCE_ESCSEQ_BOLD_RED_DEFAULT",
        tags: "default",
        description: "Bold Red Default",
    },
    LexicalClass {
        value: 93,
        name: "SCE_ESCSEQ_BOLD_GREEN_DEFAULT",
        tags: "default",
        description: "Bold Green Default",
    },
    LexicalClass {
        value: 94,
        name: "SCE_ESCSEQ_BOLD_YELLOW_DEFAULT",
        tags: "default",
        description: "Bold Yellow Default",
    },
    LexicalClass {
        value: 95,
        name: "SCE_ESCSEQ_BOLD_BLUE_DEFAULT",
        tags: "default",
        description: "Bold Blue Default",
    },
    LexicalClass {
        value: 96,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_DEFAULT",
        tags: "default",
        description: "Bold Magenta Default",
    },
    LexicalClass {
        value: 97,
        name: "SCE_ESCSEQ_BOLD_CYAN_DEFAULT",
        tags: "default",
        description: "Bold Cyan Default",
    },
    LexicalClass {
        value: 98,
        name: "SCE_ESCSEQ_BOLD_WHITE_DEFAULT",
        tags: "default",
        description: "Bold White Default",
    },
    LexicalClass {
        value: 99,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_BLACK",
        tags: "default",
        description: "Bold Default Black",
    },
    LexicalClass {
        value: 100,
        name: "SCE_ESCSEQ_BOLD_BLACK_BLACK",
        tags: "default",
        description: "Bold Black Black",
    },
    LexicalClass {
        value: 101,
        name: "SCE_ESCSEQ_BOLD_RED_BLACK",
        tags: "default",
        description: "Bold Red Black",
    },
    LexicalClass {
        value: 102,
        name: "SCE_ESCSEQ_BOLD_GREEN_BLACK",
        tags: "default",
        description: "Bold Green Black",
    },
    LexicalClass {
        value: 103,
        name: "SCE_ESCSEQ_BOLD_YELLOW_BLACK",
        tags: "default",
        description: "Bold Yellow Black",
    },
    LexicalClass {
        value: 104,
        name: "SCE_ESCSEQ_BOLD_BLUE_BLACK",
        tags: "default",
        description: "Bold Blue Black",
    },
    LexicalClass {
        value: 105,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_BLACK",
        tags: "default",
        description: "Bold Magenta Black",
    },
    LexicalClass {
        value: 106,
        name: "SCE_ESCSEQ_BOLD_CYAN_BLACK",
        tags: "default",
        description: "Bold Cyan Black",
    },
    LexicalClass {
        value: 107,
        name: "SCE_ESCSEQ_BOLD_WHITE_BLACK",
        tags: "default",
        description: "Bold White Black",
    },
    LexicalClass {
        value: 108,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_RED",
        tags: "default",
        description: "Bold Default Red",
    },
    LexicalClass {
        value: 109,
        name: "SCE_ESCSEQ_BOLD_BLACK_RED",
        tags: "default",
        description: "Bold Black Red",
    },
    LexicalClass {
        value: 110,
        name: "SCE_ESCSEQ_BOLD_RED_RED",
        tags: "default",
        description: "Bold Red Red",
    },
    LexicalClass {
        value: 111,
        name: "SCE_ESCSEQ_BOLD_GREEN_RED",
        tags: "default",
        description: "Bold Green Red",
    },
    LexicalClass {
        value: 112,
        name: "SCE_ESCSEQ_BOLD_YELLOW_RED",
        tags: "default",
        description: "Bold Yellow Red",
    },
    LexicalClass {
        value: 113,
        name: "SCE_ESCSEQ_BOLD_BLUE_RED",
        tags: "default",
        description: "Bold Blue Red",
    },
    LexicalClass {
        value: 114,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_RED",
        tags: "default",
        description: "Bold Magenta Red",
    },
    LexicalClass {
        value: 115,
        name: "SCE_ESCSEQ_BOLD_CYAN_RED",
        tags: "default",
        description: "Bold Cyan Red",
    },
    LexicalClass {
        value: 116,
        name: "SCE_ESCSEQ_BOLD_WHITE_RED",
        tags: "default",
        description: "Bold White Red",
    },
    LexicalClass {
        value: 117,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_GREEN",
        tags: "default",
        description: "Bold Default Green",
    },
    LexicalClass {
        value: 118,
        name: "SCE_ESCSEQ_BOLD_BLACK_GREEN",
        tags: "default",
        description: "Bold Black Green",
    },
    LexicalClass {
        value: 119,
        name: "SCE_ESCSEQ_BOLD_RED_GREEN",
        tags: "default",
        description: "Bold Red Green",
    },
    LexicalClass {
        value: 120,
        name: "SCE_ESCSEQ_BOLD_GREEN_GREEN",
        tags: "default",
        description: "Bold Green Green",
    },
    LexicalClass {
        value: 121,
        name: "SCE_ESCSEQ_BOLD_YELLOW_GREEN",
        tags: "default",
        description: "Bold Yellow Green",
    },
    LexicalClass {
        value: 122,
        name: "SCE_ESCSEQ_BOLD_BLUE_GREEN",
        tags: "default",
        description: "Bold Blue Green",
    },
    LexicalClass {
        value: 123,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_GREEN",
        tags: "default",
        description: "Bold Magenta Green",
    },
    LexicalClass {
        value: 124,
        name: "SCE_ESCSEQ_BOLD_CYAN_GREEN",
        tags: "default",
        description: "Bold Cyan Green",
    },
    LexicalClass {
        value: 125,
        name: "SCE_ESCSEQ_BOLD_WHITE_GREEN",
        tags: "default",
        description: "Bold White Green",
    },
    LexicalClass {
        value: 126,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_YELLOW",
        tags: "default",
        description: "Bold Default Yellow",
    },
    LexicalClass {
        value: 127,
        name: "SCE_ESCSEQ_BOLD_BLACK_YELLOW",
        tags: "default",
        description: "Bold Black Yellow",
    },
    LexicalClass {
        value: 128,
        name: "SCE_ESCSEQ_BOLD_RED_YELLOW",
        tags: "default",
        description: "Bold Red Yellow",
    },
    LexicalClass {
        value: 129,
        name: "SCE_ESCSEQ_BOLD_GREEN_YELLOW",
        tags: "default",
        description: "Bold Green Yellow",
    },
    LexicalClass {
        value: 130,
        name: "SCE_ESCSEQ_BOLD_YELLOW_YELLOW",
        tags: "default",
        description: "Bold Yellow Yellow",
    },
    LexicalClass {
        value: 131,
        name: "SCE_ESCSEQ_BOLD_BLUE_YELLOW",
        tags: "default",
        description: "Bold Blue Yellow",
    },
    LexicalClass {
        value: 132,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_YELLOW",
        tags: "default",
        description: "Bold Magenta Yellow",
    },
    LexicalClass {
        value: 133,
        name: "SCE_ESCSEQ_BOLD_CYAN_YELLOW",
        tags: "default",
        description: "Bold Cyan Yellow",
    },
    LexicalClass {
        value: 134,
        name: "SCE_ESCSEQ_BOLD_WHITE_YELLOW",
        tags: "default",
        description: "Bold White Yellow",
    },
    LexicalClass {
        value: 135,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_BLUE",
        tags: "default",
        description: "Bold Default Blue",
    },
    LexicalClass {
        value: 136,
        name: "SCE_ESCSEQ_BOLD_BLACK_BLUE",
        tags: "default",
        description: "Bold Black Blue",
    },
    LexicalClass {
        value: 137,
        name: "SCE_ESCSEQ_BOLD_RED_BLUE",
        tags: "default",
        description: "Bold Red Blue",
    },
    LexicalClass {
        value: 138,
        name: "SCE_ESCSEQ_BOLD_GREEN_BLUE",
        tags: "default",
        description: "Bold Green Blue",
    },
    LexicalClass {
        value: 139,
        name: "SCE_ESCSEQ_BOLD_YELLOW_BLUE",
        tags: "default",
        description: "Bold Yellow Blue",
    },
    LexicalClass {
        value: 140,
        name: "SCE_ESCSEQ_BOLD_BLUE_BLUE",
        tags: "default",
        description: "Bold Blue Blue",
    },
    LexicalClass {
        value: 141,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_BLUE",
        tags: "default",
        description: "Bold Magenta Blue",
    },
    LexicalClass {
        value: 142,
        name: "SCE_ESCSEQ_BOLD_CYAN_BLUE",
        tags: "default",
        description: "Bold Cyan Blue",
    },
    LexicalClass {
        value: 143,
        name: "SCE_ESCSEQ_BOLD_WHITE_BLUE",
        tags: "default",
        description: "Bold White Blue",
    },
    LexicalClass {
        value: 144,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_MAGENTA",
        tags: "default",
        description: "Bold Default Magenta",
    },
    LexicalClass {
        value: 145,
        name: "SCE_ESCSEQ_BOLD_BLACK_MAGENTA",
        tags: "default",
        description: "Bold Black Magenta",
    },
    LexicalClass {
        value: 146,
        name: "SCE_ESCSEQ_BOLD_RED_MAGENTA",
        tags: "default",
        description: "Bold Red Magenta",
    },
    LexicalClass {
        value: 147,
        name: "SCE_ESCSEQ_BOLD_GREEN_MAGENTA",
        tags: "default",
        description: "Bold Green Magenta",
    },
    LexicalClass {
        value: 148,
        name: "SCE_ESCSEQ_BOLD_YELLOW_MAGENTA",
        tags: "default",
        description: "Bold Yellow Magenta",
    },
    LexicalClass {
        value: 149,
        name: "SCE_ESCSEQ_BOLD_BLUE_MAGENTA",
        tags: "default",
        description: "Bold Blue Magenta",
    },
    LexicalClass {
        value: 150,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_MAGENTA",
        tags: "default",
        description: "Bold Magenta Magenta",
    },
    LexicalClass {
        value: 151,
        name: "SCE_ESCSEQ_BOLD_CYAN_MAGENTA",
        tags: "default",
        description: "Bold Cyan Magenta",
    },
    LexicalClass {
        value: 152,
        name: "SCE_ESCSEQ_BOLD_WHITE_MAGENTA",
        tags: "default",
        description: "Bold White Magenta",
    },
    LexicalClass {
        value: 153,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_CYAN",
        tags: "default",
        description: "Bold Default Cyan",
    },
    LexicalClass {
        value: 154,
        name: "SCE_ESCSEQ_BOLD_BLACK_CYAN",
        tags: "default",
        description: "Bold Black Cyan",
    },
    LexicalClass {
        value: 155,
        name: "SCE_ESCSEQ_BOLD_RED_CYAN",
        tags: "default",
        description: "Bold Red Cyan",
    },
    LexicalClass {
        value: 156,
        name: "SCE_ESCSEQ_BOLD_GREEN_CYAN",
        tags: "default",
        description: "Bold Green Cyan",
    },
    LexicalClass {
        value: 157,
        name: "SCE_ESCSEQ_BOLD_YELLOW_CYAN",
        tags: "default",
        description: "Bold Yellow Cyan",
    },
    LexicalClass {
        value: 158,
        name: "SCE_ESCSEQ_BOLD_BLUE_CYAN",
        tags: "default",
        description: "Bold Blue Cyan",
    },
    LexicalClass {
        value: 159,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_CYAN",
        tags: "default",
        description: "Bold Magenta Cyan",
    },
    LexicalClass {
        value: 160,
        name: "SCE_ESCSEQ_BOLD_CYAN_CYAN",
        tags: "default",
        description: "Bold Cyan Cyan",
    },
    LexicalClass {
        value: 161,
        name: "SCE_ESCSEQ_BOLD_WHITE_CYAN",
        tags: "default",
        description: "Bold White Cyan",
    },
    LexicalClass {
        value: 162,
        name: "SCE_ESCSEQ_BOLD_DEFAULT_WHITE",
        tags: "default",
        description: "Bold Default White",
    },
    LexicalClass {
        value: 163,
        name: "SCE_ESCSEQ_BOLD_BLACK_WHITE",
        tags: "default",
        description: "Bold Black White",
    },
    LexicalClass {
        value: 164,
        name: "SCE_ESCSEQ_BOLD_RED_WHITE",
        tags: "default",
        description: "Bold Red White",
    },
    LexicalClass {
        value: 165,
        name: "SCE_ESCSEQ_BOLD_GREEN_WHITE",
        tags: "default",
        description: "Bold Green White",
    },
    LexicalClass {
        value: 166,
        name: "SCE_ESCSEQ_BOLD_YELLOW_WHITE",
        tags: "default",
        description: "Bold Yellow White",
    },
    LexicalClass {
        value: 167,
        name: "SCE_ESCSEQ_BOLD_BLUE_WHITE",
        tags: "default",
        description: "Bold Blue White",
    },
    LexicalClass {
        value: 168,
        name: "SCE_ESCSEQ_BOLD_MAGENTA_WHITE",
        tags: "default",
        description: "Bold Magenta White",
    },
    LexicalClass {
        value: 169,
        name: "SCE_ESCSEQ_BOLD_CYAN_WHITE",
        tags: "default",
        description: "Bold Cyan White",
    },
    LexicalClass {
        value: 170,
        name: "SCE_ESCSEQ_BOLD_WHITE_WHITE",
        tags: "default",
        description: "Bold White White",
    },
    LexicalClass {
        value: 171,
        name: "SCE_ESCSEQ_IDENTIFIER",
        tags: "default",
        description: "Sequence Identifier",
    },
    LexicalClass {
        value: 172,
        name: "SCE_ESCSEQ_UNKNOWN",
        tags: "default",
        description: "Sequence Unknown",
    },
];

/// Options used for `LexerEscSeq`.
#[derive(Clone, Copy, Default)]
struct OptionsEscSeq {
    colour_text: bool,
}

fn make_option_set() -> OptionSet<OptionsEscSeq> {
    let mut os = OptionSet::new();
    os.define_property_bool(
        "lexer.escseq.colour.text",
        |o: &mut OptionsEscSeq, v| set_option_value_bool(&mut o.colour_text, v),
        "Set to 1 to colour text following the escape sequences.",
    );
    os.define_word_list_sets(&[]);
    os
}

/// `Is0To9`.
fn is_0_to_9(ch: i32) -> bool {
    (ch >= i32::from(b'0')) && (ch <= i32::from(b'9'))
}

/// `SequenceEnd`.
fn sequence_end(ch: i32) -> bool {
    (ch == 0) || ((ch >= i32::from(b'@')) && (ch <= i32::from(b'~')))
}

/// Byte at `i` of `seq`, 0 past the end (the NUL terminator of the
/// reference C string).
fn at(seq: &[u8], i: usize) -> i32 {
    i32::from(seq.get(i).copied().unwrap_or(0))
}

/// `StyleFromSequence`.
fn style_from_sequence(seq: &[u8]) -> i32 {
    let mut fore = 0;
    let mut back = 0;
    let mut bold = 0;

    let mut i = 0usize;
    while !sequence_end(at(seq, i)) {
        if is_0_to_9(at(seq, i)) {
            // Get up to 3 digits
            let mut base = at(seq, i) - i32::from(b'0');

            for _ in 0..2 {
                if !is_0_to_9(at(seq, i + 1)) {
                    break;
                }

                base *= 10;
                base += at(seq, i + 1) - i32::from(b'0');
                i += 1;
            }

            if base == 0 {
                // Reset to default
                fore = 0;
                back = 0;
                bold = 0;
            } else if base == 1 {
                // Set style as bright
                bold = 1;
            } else if base == 22 {
                // Set style as not bright
                bold = 0;
            } else if (30..=37).contains(&base) {
                // Set dim fore style
                fore = base - 29;
            } else if (90..=97).contains(&base) {
                // Set bright fore style
                fore = base - 89;
                bold = 1;
            } else if (40..=47).contains(&base) {
                // Set dim back style
                back = base - 39;
            } else if (100..=107).contains(&base) {
                // Set dim back style
                back = base - 99;
            }
        }

        i += 1;
    }

    // Set fore style as bright style if bold is set
    if bold != 0 {
        fore += 81;
    }

    // Set to a single style
    let mut style = fore + back * 9;

    // Skip the reserved style range between 30 and 40
    if style >= 31 {
        style += 9;
    }

    style
}

/// `strstr` on the NUL-terminated view of the line: the offset of the next
/// `\x1b[` at or after `from`, if any.
fn find_csi(line: &[u8], from: usize) -> Option<usize> {
    if from >= line.len() {
        return None;
    }
    let mut i = from;
    while i + 1 < line.len() {
        if line[i] == 0x1b && line[i + 1] == b'[' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// `ColouriseEscSeqLine`.
fn colourise_esc_seq_line(
    line_buffer: &[u8],
    end_pos: SciPosition,
    styler: &mut LexAccessor<'_>,
    colour_text: bool,
) {
    let length_line = line_buffer.len() as SciPosition;
    let style = SCE_ESCSEQ_DEFAULT;

    // The reference searches the NUL-terminated c_str(), so embedded NULs
    // truncate the searched portion.
    let line = match line_buffer.iter().position(|&b| b == 0) {
        Some(n) => &line_buffer[..n],
        None => line_buffer,
    };

    if find_csi(line, 0).is_some() {
        let start_pos = end_pos - length_line;
        let mut line_portion = 0usize;
        let mut start_portion = start_pos;
        let mut portion_style = style;

        while let Some(seq_off) = find_csi(line, line_portion) {
            if seq_off > line_portion {
                styler.colour_to(
                    (start_portion + (seq_off - line_portion) as SciPosition) as usize,
                    portion_style,
                );
            }

            let mut end_seq = seq_off + 2;
            while !sequence_end(at(line, end_seq)) {
                end_seq += 1;
            }

            let end_seq_position = start_portion + (end_seq - line_portion) as SciPosition + 1;

            match at(line, end_seq) {
                0 => {
                    styler.colour_to(end_pos as usize, SCE_ESCSEQ_UNKNOWN);
                    return;
                }
                ch if ch == i32::from(b'm') => {
                    // Colour command
                    styler.colour_to(end_seq_position as usize, SCE_ESCSEQ_IDENTIFIER);
                    portion_style = if colour_text {
                        style_from_sequence(&line[seq_off + 2..])
                    } else {
                        style
                    };
                }
                ch if ch == i32::from(b'K') => {
                    // Erase to end of line -> ignore
                    styler.colour_to(end_seq_position as usize, SCE_ESCSEQ_IDENTIFIER);
                }
                _ => {
                    styler.colour_to(end_seq_position as usize, SCE_ESCSEQ_UNKNOWN);
                    portion_style = style;
                }
            }

            start_portion = end_seq_position;
            line_portion = end_seq + 1;
        }

        styler.colour_to(end_pos as usize, portion_style);
    }
}

/// The terminal escape sequence lexer (`LexerEscSeq`).
pub struct LexerEscSeq {
    options: OptionsEscSeq,
    option_set: OptionSet<OptionsEscSeq>,
}

impl Default for LexerEscSeq {
    fn default() -> Self {
        Self::new()
    }
}

impl LexerEscSeq {
    pub fn new() -> Self {
        Self {
            options: OptionsEscSeq::default(),
            option_set: make_option_set(),
        }
    }

    /// `LexerEscSeq::Lex`.
    fn lex_esc_seq(
        &mut self,
        start_pos: usize,
        length: isize,
        _init_style: i32,
        doc: &mut dyn Document,
    ) {
        let mut styler = LexAccessor::new(doc);
        styler.start_at(start_pos);
        styler.start_segment(start_pos);

        let end_pos = start_pos as SciPosition + length;
        let mut line = styler.get_line(start_pos as SciPosition);
        let mut start_of_line = styler.line_start(line);
        // One buffer reused across lines, like the reference's
        // fixed stack array; `get_range` would allocate per line.
        let mut line_buffer: Vec<u8> = Vec::new();
        while start_of_line < end_pos {
            let end_line = styler.line_start(line + 1);
            styler.get_range_into_vec(&mut line_buffer, start_of_line, end_line);
            colourise_esc_seq_line(
                &line_buffer,
                end_line - 1,
                &mut styler,
                self.options.colour_text,
            );
            line += 1;
            start_of_line = end_line;
        }

        styler.flush();
    }
}

impl Lexer5 for LexerEscSeq {
    fn fold(
        &mut self,
        _start_pos: usize,
        _length_doc: isize,
        _init_style: i32,
        _doc: &mut dyn Document,
    ) {
        // Upstream registers no folder for this lexer.
    }

    fn property_names(&mut self) -> String {
        self.option_set.property_names().to_string()
    }

    fn property_type(&mut self, name: &str) -> i32 {
        self.option_set.property_type(name)
    }

    fn describe_property(&mut self, name: &str) -> String {
        self.option_set.describe_property(name).to_string()
    }

    fn property_set(&mut self, key: &str, val: &[u8]) -> isize {
        if self.option_set.property_set(&mut self.options, key, val) {
            0
        } else {
            -1
        }
    }

    fn property_get(&mut self, key: &str) -> Vec<u8> {
        self.option_set.property_get(key).unwrap_or(&[]).to_vec()
    }

    fn describe_word_list_sets(&mut self) -> String {
        self.option_set.describe_word_list_sets().to_string()
    }

    fn word_list_set(&mut self, _n: i32, _wl: &[u8]) -> isize {
        // The reference DefaultLexer rejects every word list.
        -1
    }

    fn lex(
        &mut self,
        start_pos: usize,
        length_doc: isize,
        init_style: i32,
        doc: &mut dyn Document,
    ) {
        self.lex_esc_seq(start_pos, length_doc, init_style, doc);
    }

    fn named_styles(&mut self) -> i32 {
        LEXICAL_CLASSES.len() as i32
    }

    fn name_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].name.to_string()
        } else {
            String::new()
        }
    }

    fn tags_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].tags.to_string()
        } else {
            String::new()
        }
    }

    fn description_of_style(&mut self, style: i32) -> String {
        if (style as usize) < LEXICAL_CLASSES.len() {
            LEXICAL_CLASSES[style as usize].description.to_string()
        } else {
            String::new()
        }
    }

    fn get_name(&mut self) -> String {
        "escseq".to_string()
    }

    fn get_identifier(&mut self) -> i32 {
        SCLEX_ESCSEQ
    }
}

/// Module descriptor for the `escseq` lexer.
pub static LM_ESCSEQ: LexerModule = LexerModule {
    language: SCLEX_ESCSEQ,
    language_name: "escseq",
    word_list_descriptions: Some(&[]),
    lex_classes: LEXICAL_CLASSES,
    factory: || Box::new(LexerEscSeq::new()),
};
