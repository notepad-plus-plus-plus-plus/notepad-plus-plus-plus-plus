/*
 * textdetect.h — public C API of the EncodeDetect character encoding
 * detection library.
 *
 * EncodeDetect detects the character encoding of byte streams: Unicode
 * formats, ISO-2022 escape charsets, multi-byte CJK encodings and 35
 * single-byte legacy charsets across 40+ languages, with per-candidate
 * confidence and language identification.
 *
 * Library:  libtextdetect (link with -ltextdetect; textdetect.dll /
 *           textdetect.lib on Windows)
 * Soname:   libtextdetect.so.0 (Linux), libtextdetect.0.dylib (macOS)
 *
 * The same shared library also exports the twelve uchardet_*
 * compatibility symbols (see uchardet.h) for source-level
 * compatibility with existing uchardet consumers; a drop-in
 * libuchardet replacement file is shipped separately.
 *
 * Copyright (c) 2025 The EncodeDetect contributors.
 * Dual-licensed under the MIT or Apache-2.0 licenses (see the LICENSE
 * files in the distribution). The uchardet compatibility header and
 * the detection data tables carry additional notices; see
 * THIRD-PARTY-NOTICES.md.
 */
#ifndef TEXTDETECT_H___
#define TEXTDETECT_H___

#ifdef __cplusplus
extern "C" {
#endif

#include <stddef.h>

#if defined(TEXTDETECT_SHARED) && (defined(_WIN32) || defined(__CYGWIN__))
#ifdef BUILDING_TEXTDETECT
#define TEXTDETECT_INTERFACE __declspec(dllexport)
#else
#define TEXTDETECT_INTERFACE __declspec(dllimport)
#endif
#else
#define TEXTDETECT_INTERFACE
#endif

/**
 * A handle for an EncodeDetect encoding detector.
 *
 * A handle owns one detector and its result cache. Handles are fully
 * independent: distinct handles may be used from different threads at
 * the same time. A single handle must not be used concurrently from
 * multiple threads.
 */
typedef struct textdetect * textdetect_t;

/**
 * Create an encoding detector.
 *
 * @return an opaque handle owned by the caller; release it with
 *         textdetect_free(). Allocation failure terminates the
 *         process (the library does not return NULL).
 */
TEXTDETECT_INTERFACE textdetect_t textdetect_new(void);

/**
 * Delete an encoding detector. Passing NULL is a safe no-op.
 *
 * @param td [in] the handle to delete. Using it afterwards is
 *               undefined behaviour.
 */
TEXTDETECT_INTERFACE void textdetect_free(textdetect_t td);

/**
 * Feed data to an encoding detector.
 *
 * The detector is able to shortcut processing when it reaches certainty
 * for an encoding, so you should not worry about limiting input data.
 * As far as you should be concerned: the more the better.
 *
 * A call with len == 0 is a no-op that returns 0 without touching the
 * handle or the data pointer. A NULL handle, or a NULL data pointer
 * with a positive length, is rejected safely with a non-zero return
 * value instead of crashing.
 *
 * @param td   [in] handle of a detector
 * @param data [in] bytes to feed (may be freed immediately after)
 * @param len  [in] number of bytes of data
 * @return 0 on success, non-zero on failure.
 */
TEXTDETECT_INTERFACE int textdetect_feed(textdetect_t td,
                                         const void *data,
                                         size_t      len);

/**
 * Notify an encoding detector that all data has been fed. After this
 * call the candidate getters report the detection results.
 *
 * @param td [in] handle of a detector
 */
TEXTDETECT_INTERFACE void textdetect_finish(textdetect_t td);

/**
 * Reset an encoding detector for reuse on new input. Language weights
 * set with textdetect_weigh_language() survive a reset.
 *
 * @param td [in] handle of a detector
 */
TEXTDETECT_INTERFACE void textdetect_reset(textdetect_t td);

/**
 * Number of reported candidates for the last finished detection.
 * Candidates below the reporting threshold are not included; an empty
 * input reports 0.
 *
 * @param td [in] handle of a detector
 * @return the candidate count (0 for a NULL handle).
 */
TEXTDETECT_INTERFACE size_t textdetect_num_candidates(const textdetect_t td);

/**
 * Get an iconv-compatible name of the encoding of candidate @p index.
 *
 * Candidates are sorted by descending confidence, so index 0 is the
 * best answer.
 *
 * @param td    [in] handle of a detector
 * @param index [in] candidate index (0-based)
 * @return the encoding name (e.g. "UTF-8", "KOI8-R", "SHIFT_JIS"),
 *         or "" when the index is out of range or nothing was
 *         detected. The string is owned by the detector and remains
 *         valid until the next mutating call (textdetect_feed with a
 *         positive length, textdetect_finish, textdetect_reset, the
 *         weighting calls) or textdetect_free(); copy it if you need
 *         it longer.
 */
TEXTDETECT_INTERFACE const char *textdetect_encoding(const textdetect_t td,
                                                     size_t            index);

/**
 * Get the language of candidate @p index, when the detected encoding
 * implies one.
 *
 * @param td    [in] handle of a detector
 * @param index [in] candidate index (0-based)
 * @return an ISO language code (e.g. "ru", "zh"), or NULL when the
 *         candidate has no language or the index is out of range.
 *         The string has the same lifetime as the encoding strings.
 */
TEXTDETECT_INTERFACE const char *textdetect_language(const textdetect_t td,
                                                     size_t            index);

/**
 * Get the confidence of candidate @p index.
 *
 * Confidence is a value in [0.0, 1.0]. It is a relative score for
 * ranking candidates of one detection, not a calibrated probability.
 *
 * @param td    [in] handle of a detector
 * @param index [in] candidate index (0-based)
 * @return the confidence, or 0.0 when the index is out of range.
 */
TEXTDETECT_INTERFACE float textdetect_confidence(const textdetect_t td,
                                                 size_t            index);

/**
 * Bias candidate ranking towards (or away from) a language: candidates
 * whose language equals @p language get their confidence multiplied by
 * @p weight for ranking purposes. Candidates without a language are
 * governed by the default weight (textdetect_set_default_weight()).
 *
 * Calling this function switches the getters to the weighted ranking,
 * even when the language name matches nothing. Weights survive
 * textdetect_reset().
 *
 * @param td       [in] handle of a detector
 * @param language [in] NUL-terminated ISO language code; NULL is a
 *                  safe no-op
 * @param weight   [in] multiplier (1.0 leaves ranking unchanged)
 */
TEXTDETECT_INTERFACE void textdetect_weigh_language(textdetect_t td,
                                                    const char *language,
                                                    float       weight);

/**
 * Set the weight applied to candidates whose language has no explicit
 * weight and to candidates without a language.
 *
 * @param td     [in] handle of a detector
 * @param weight [in] multiplier (1.0 leaves ranking unchanged)
 */
TEXTDETECT_INTERFACE void textdetect_set_default_weight(textdetect_t td,
                                                        float       weight);

/**
 * Get the library version.
 *
 * @return a NUL-terminated static version string (e.g. "0.1.0"),
 *         valid for the lifetime of the process.
 */
TEXTDETECT_INTERFACE const char *textdetect_version(void);

/* ------------------------------------------------------------------ */
/* ABI v2 — the additive textdetect2_* surface (frozen like v1).      */
/* ------------------------------------------------------------------ */

/*
 * The v2 symbols coexist with the v1 API above: the twenty-four v1
 * symbols never change, and the SONAME stays libtextdetect.so.0 for
 * as long as the exported surface stays purely additive (the policy
 * this freeze documents). C consumers feature-detect v2 through
 * textdetect2_abi_version() (or by probing for textdetect2_detect).
 *
 * v2 adds what v1 cannot express without breaking it: stable integer
 * EncodingIds with name/label lookup, and a one-shot batch detection
 * entry point with mode/hint flags. Ids are append-only: new
 * encodings extend the range, existing ids are never renumbered, so
 * an id compiled against one release stays valid on every later one.
 */

/** The revision of the v2 surface implemented by this library. */
#define TEXTDETECT2_ABI_VERSION 2

/** The absent/unknown encoding id returned by the lookup functions. */
#define TEXTDETECT2_ID_NONE 0xFFFFFFFFu

/* Detection flags for textdetect2_detect(). The policy flags only
 * take effect together with TEXTDETECT2_FLAG_MODE_MODERN: compat mode
 * (the default) is the frozen reference pipeline and takes no
 * configuration. */
#define TEXTDETECT2_FLAG_MODE_MODERN   0x1u
#define TEXTDETECT2_FLAG_UTF8_DENY     0x2u
#define TEXTDETECT2_FLAG_ISO2022JP_DENY 0x4u
#define TEXTDETECT2_FLAG_BOMLESS_UTF16_32 0x8u

/* Provenance codes reported in textdetect2_result_t::method. */
#define TEXTDETECT2_METHOD_BOM 0u
#define TEXTDETECT2_METHOD_VALIDATED_UTF8 1u
#define TEXTDETECT2_METHOD_STATISTICAL 2u
#define TEXTDETECT2_METHOD_HEURISTIC 3u

/** One ranked detection result row. */
typedef struct textdetect2_result {
    /** The encoding's stable id (0..textdetect2_id_count()-1). */
    unsigned int encoding;
    /** The ISO language code, or NULL when the encoding implies none.
     *  Static for the process lifetime. */
    const char *language;
    /** The relative confidence in [0.0, 1.0]. */
    float confidence;
    /** The provenance code (TEXTDETECT2_METHOD_*). */
    unsigned int method;
} textdetect2_result_t;

/**
 * The v2 revision of this library (currently 2).
 */
TEXTDETECT_INTERFACE unsigned int textdetect2_abi_version(void);

/**
 * The number of stable encoding ids (54 today; append-only).
 */
TEXTDETECT_INTERFACE unsigned int textdetect2_id_count(void);

/**
 * Get the iconv-compatible name of an encoding id — the same string
 * textdetect_encoding() reports.
 *
 * @param id [in] an encoding id
 * @return the NUL-terminated name (e.g. "UTF-8", "KOI8-R",
 *         "SHIFT_JIS") or NULL for an out-of-range id. The pointer is
 *         static and valid for the lifetime of the process.
 */
TEXTDETECT_INTERFACE const char *textdetect2_id_name(unsigned int id);

/**
 * Get the canonical (WHATWG-preferred) label of an encoding id.
 *
 * @param id [in] an encoding id
 * @return the NUL-terminated label (e.g. "windows-1252",
 *         "x-mac-cyrillic") or NULL for an out-of-range id. The
 *         pointer is static and valid for the lifetime of the
 *         process.
 */
TEXTDETECT_INTERFACE const char *textdetect2_id_label(unsigned int id);

/**
 * Get the id of an iconv-compatible encoding name — the exact,
 * case-sensitive spelling this library reports ("KOI8-R", not
 * "koi8-r"; use textdetect2_label_id() for folded lookups).
 *
 * @param name [in] NUL-terminated encoding name; NULL is a safe
 *              no-op answer of TEXTDETECT2_ID_NONE
 * @return the encoding id, or TEXTDETECT2_ID_NONE for NULL, invalid
 *         UTF-8 or an unknown name.
 */
TEXTDETECT_INTERFACE unsigned int textdetect2_name_id(const char *name);

/**
 * Get the id of an encoding label, folded case- and
 * whitespace-insensitively like the WHATWG label algorithm ("UTF8",
 * "  windows-1252 " and "x-sjis" all resolve).
 *
 * @param label [in] NUL-terminated label; NULL is a safe no-op
 *               answer of TEXTDETECT2_ID_NONE
 * @return the encoding id, or TEXTDETECT2_ID_NONE for NULL or an
 *         unknown label.
 */
TEXTDETECT_INTERFACE unsigned int textdetect2_label_id(const char *label);

/**
 * One-shot detection: one buffer in, the ranked candidates out — no
 * handle, no cross-call state.
 *
 * Runs a fresh detector over data with the mode selected by flags:
 * flags without TEXTDETECT2_FLAG_MODE_MODERN is the compat pipeline,
 * bit-exact with the v1 handle API over the same bytes; the Modern
 * mode additionally applies the UTF-8 / ISO-2022-JP policy flags and
 * the opt-in BOM-less UTF-16/32 heuristic.
 *
 * Writes up to out_cap result rows into out in ranked order and
 * returns the full candidate count (which may exceed out_cap — call
 * with out_cap == 0 and an unused out to size the buffer, then call
 * again). An empty or undetected input returns 0; -1 signals invalid
 * arguments (out == NULL with out_cap > 0, or data == NULL with
 * len > 0).
 *
 * The rows' language pointers and the id/name tables are static for
 * the process lifetime; the encoding arrives as an id to be resolved
 * through textdetect2_id_name().
 *
 * @param data    [in] the bytes to detect (may be freed immediately)
 * @param len     [in] the number of bytes
 * @param flags   [in] TEXTDETECT2_FLAG_* combination (0 = compat)
 * @param out     [out] array of out_cap result rows, or NULL with
 *                out_cap == 0 for a size query
 * @param out_cap [in] the capacity of the out array
 * @return the full candidate count, or -1 on invalid arguments.
 */
TEXTDETECT_INTERFACE int textdetect2_detect(const void *data,
                                             size_t len,
                                             unsigned int flags,
                                             textdetect2_result_t *out,
                                             size_t out_cap);

#ifdef __cplusplus
}
#endif

#endif /* TEXTDETECT_H___ */
