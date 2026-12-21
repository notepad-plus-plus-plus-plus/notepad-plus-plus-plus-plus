/*
 * textdetect.h — public C API of the TextDetect character encoding
 * detection library.
 *
 * TextDetect detects the character encoding of byte streams: Unicode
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
 * compatibility with existing uchardet consumers; the drop-in
 * replacement *file* for upstream libuchardet is shipped separately.
 *
 * Copyright (c) 2025 The TextDetect contributors.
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
 * A handle for a TextDetect encoding detector.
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

#ifdef __cplusplus
}
#endif

#endif /* TEXTDETECT_H___ */
