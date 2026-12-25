#!/usr/bin/env python3
"""Generate embedded C byte-array samples for the ABI test suite.

The texts are plain sample sentences; the interesting part is the target
encoding. Expected detection results are NOT guessed here — they are
derived by running the upstream oracle library (see differential_abi).
"""
import codecs
import unicodedata


def NFD(text: str) -> str:
    return unicodedata.normalize("NFD", text)

SAMPLES = [
    # (C identifier, description, text, target encoding)
    ("sjis_jp", "Shift-JIS Japanese", "こんにちは世界。これはテスト用の文章です。日本語の文字コードを判定します。", "shift_jis"),
    ("eucjp_jp", "EUC-JP Japanese", "こんにちは世界。これはテスト用の文章です。日本語の文字コードを判定します。", "euc_jp"),
    ("iso2022jp_jp", "ISO-2022-JP Japanese", "こんにちは世界。これはテスト用の文章です。日本語の文字コードを判定します。", "iso2022_jp"),
    ("big5_tw", "Big5 Traditional Chinese", "這是一個測試用的文件。偵測文字編碼是這個程式的功能。中文字有很多常用的字。", "big5"),
    ("euctw_tw", "EUC-TW Traditional Chinese", "這是一個測試用的文件。偵測文字編碼是這個程式的功能。中文字有很多常用的字。", "euc_tw"),
    ("gb18030_cn", "GB18030 Simplified Chinese", "这是一个测试用的文件。检测文字编码是这个程序的功能。中文有很多常用的字。", "gb18030"),
    ("euckr_kr", "EUC-KR Korean", "이것은 테스트용 파일입니다. 문자 인코딩을 감지하는 것이 이 프로그램의 기능입니다. 한국어 문장입니다.", "euc_kr"),
    ("johab_kr", "Johab Korean", "이것은 테스트용 파일입니다. 문자 인코딩을 감지하는 것이 이 프로그램의 기능입니다. 한국어 문장입니다.", "johab"),
    ("iso2022kr_kr", "ISO-2022-KR Korean", "이것은 테스트용 파일입니다. 문자 인코딩을 감지하는 것이 이 프로그램의 기능입니다. 한국어 문장입니다.", "iso2022_kr"),
    ("koi8r_ru", "KOI8-R Russian", "Съешь же ещё этих мягких французских булок, да выпей чаю. Утро в маленьком портовом городе.", "koi8_r"),
    ("cp1251_ru", "windows-1251 Russian", "Съешь же ещё этих мягких французских булок, да выпей чаю. Утро в маленьком портовом городе.", "cp1251"),
    ("iso88595_ru", "ISO-8859-5 Russian", "Съешь же ещё этих мягких французских булок, да выпей чаю. Утро в маленьком портовом городе.", "iso8859_5"),
    ("iso88597_gr", "ISO-8859-7 Greek", "Σήμερα είναι μια όμορφη μέρα για να δοκιμάσουμε τον ανιχνευτή κωδικοποίησης. Ελληνική γλώσσα.", "iso8859_7"),
    ("cp1253_gr", "windows-1253 Greek", "Σήμερα είναι μια όμορφη μέρα για να δοκιμάσουμε τον ανιχνευτή κωδικοποίησης. Ελληνική γλώσσα.", "cp1253"),
    ("iso88598_iw", "ISO-8859-8 Hebrew", "שלום עולם, זהו קובץ בדיקה לזיהוי קידוד טקסט בעברית. בדיקה מלאה.", "iso8859_8"),
    ("cp1255_iw", "windows-1255 Hebrew", "שלום עולם, זהו קובץ בדיקה לזיהוי קידוד טקסט בעברית. בדיקה מלאה.", "cp1255"),
    ("iso88596_ar", "ISO-8859-6 Arabic", "هذا ملف اختبار لكشف ترميز النصوص العربية. صباح الخير يا عالم.", "iso8859_6"),
    ("cp1256_ar", "windows-1256 Arabic", "هذا ملف اختبار لكشف ترميز النصوص العربية. صباح الخير يا عالم.", "cp1256"),
    ("iso88592_cs", "ISO-8859-2 Czech", "Příliš žluťoučký kůň úpěl ďábelské ódy. Zvláštní test češtiny pro detekci kódování.", "iso8859_2"),
    ("cp1250_cs", "windows-1250 Czech", "Příliš žluťoučký kůň úpěl ďábelské ódy. Zvláštní test češtiny pro detekci kódování.", "cp1250"),
    ("iso885913_lv", "ISO-8859-13 Latvian", "Rīga ir Latvijas galvaspilsēta. Šis ir testa fails teksta kodējuma noteikšanai latviešu valodā.", "iso8859_13"),
    ("cp1257_lv", "windows-1257 Latvian", "Rīga ir Latvijas galvaspilsēta. Šis ir testa fails teksta kodējuma noteikšanai latviešu valodā.", "cp1257"),
    ("iso885911_th", "ISO-8859-11 Thai", "นี่คือแฟ้มข้อมูลทดสอบสำหรับตรวจสอบการเข้ารหัสตัวอักษรภาษาไทย สวัสดีโลก", "iso8859_11"),
    ("cp1252_de", "windows-1252 German", "Über allen Gipfeln ist Ruh, und Täler träumen still im Abendrot. Grüße aus Köln.", "cp1252"),
    ("iso88591_fr", "ISO-8859-1 French", "Voilà un texte d'exemple en français avec des accents: éàèùç. Où est la gare s'il vous plaît?", "iso8859-1"),
    ("iso88594_et", "ISO-8859-4 Estonian", "Tere tulemast Eestisse! See on testfail teksti kodeerimise tuvastamiseks eesti keeles. Sõitsime üle jõe.", "iso8859_4"),
    ("iso885910_no", "ISO-8859-10 Norwegian", "Dette er en testfil for å oppdage tekstkoding på norsk. Årstidene skifter i nord. Æøå må brukes.", "iso8859_10"),
    ("cp1258_vi", "windows-1258 Vietnamese", "@file:crates/encode-detect/tests/corpus/vi/windows-1258.txt", "cp1258"),
    ("koi8u_uk", "KOI8-U Ukrainian", "Ще не вмерла України і слава, і воля. Це тестовий файл для визначення кодування українською мовою.", "koi8_u"),
    ("utf8_multi", "UTF-8 multilingual", "Hello мир мир мир — Привет мир —こんにちは — 안녕하세요 — μείων — žluťoučký", "utf-8"),
    ("utf8_ru", "UTF-8 Russian", "Утро в маленьком портовом городе начиналось тихо. Рыбаки проверяли сети, чинили лодки и спорили о погоде.", "utf-8"),
    ("iso2022cn_cn", "ISO-2022-CN Chinese", "这是一个测试用的文件。检测文字编码是这个程序的功能。中文有很多常用的字。", "@iso2022cn"),
    ("hzgb_cn", "HZ-GB-2312 Chinese", "这是一个测试用的文件。检测文字编码是这个程序的功能。中文有很多常用的字。", "@hzgb"),
]

def c_bytes(data: bytes) -> str:
    return ", ".join(f"0x{b:02X}" for b in data)

def encode(text: str, enc: str) -> bytes:
    try:
        return text.encode(enc, errors="strict")
    except (LookupError, UnicodeEncodeError):
        import subprocess
        return subprocess.run(
            ["iconv", "-t", enc.upper().replace("_", "-")],
            input=text.encode("utf-8"), check=True,
            stdout=subprocess.PIPE).stdout

def main():
    out = []
    out.append("/* Generated by c-tests/gen_samples.py — do not edit by hand. */")
    out.append('#include "samples.h"\n')
    for ident, desc, text, enc in SAMPLES:
        if text.startswith("@file:"):
            with open(text[len("@file:"):], "rb") as fh:
                data = fh.read()
        elif enc == "@iso2022cn":
            gb = text.encode("gb2312")
            data = b"\x1b$)A\x0e" + gb + b"\x0f Some ASCII trailer text follows here."
        elif enc == "@hzgb":
            gb = text.encode("gb2312")
            data = b"ASCII prefix. ~{" + gb + b"~} ASCII trailer."
        else:
            data = encode(text, enc)
        out.append(f"/* {desc} ({enc}, {len(data)} bytes) */")
        out.append(f"const unsigned char SAMPLE_{ident}[] = {{{c_bytes(data)}}};\n")
    with open("c-tests/samples.c", "w") as f:
        f.write("\n".join(out))

    hdr = ["/* Generated by c-tests/gen_samples.py — do not edit by hand. */",
           "#ifndef TEXTDETECT_SAMPLES_H", "#define TEXTDETECT_SAMPLES_H", "",
           "#include <stddef.h>", "",
           "#ifdef __cplusplus", "extern \"C\" {", "#endif", ""]
    for ident, desc, text, enc in SAMPLES:
        if text.startswith("@file:"):
            import os
            n = os.path.getsize(text[len("@file:"):])
        elif enc == "@iso2022cn":
            n = 4 + 1 + len(text.encode("gb2312")) + 1 + len(" Some ASCII trailer text follows here.")
        elif enc == "@hzgb":
            n = len("ASCII prefix. ~{") + len(text.encode("gb2312")) + len("~} ASCII trailer.")
        else:
            n = len(encode(text, enc))
        hdr.append(f"extern const unsigned char SAMPLE_{ident}[{n}];")
    hdr += ["", "/* One entry per sample, for iteration. */",
            "struct sample_entry {",
            "    const char *name;",
            "    const unsigned char *data;",
            "    size_t len;",
            "};",
            "extern const struct sample_entry SAMPLE_TABLE[];",
            "extern const size_t SAMPLE_TABLE_LEN;", "",
            "#ifdef __cplusplus", "}", "#endif", "",
            "#endif", ""]
    with open("c-tests/samples.h", "w") as f:
        f.write("\n".join(hdr))

    tbl = ["/* Generated by c-tests/gen_samples.py — do not edit by hand. */",
           '#include "samples.h"', "",
           "const struct sample_entry SAMPLE_TABLE[] = {"]
    for ident, desc, _, _ in SAMPLES:
        tbl.append(f"    {{ \"{ident}\", SAMPLE_{ident}, sizeof(SAMPLE_{ident}) }},")
    tbl += ["};", "", f"const size_t SAMPLE_TABLE_LEN = {len(SAMPLES)};", ""]
    with open("c-tests/samples_table.c", "w") as f:
        f.write("\n".join(tbl))
    print(f"wrote {len(SAMPLES)} samples")

if __name__ == "__main__":
    main()
