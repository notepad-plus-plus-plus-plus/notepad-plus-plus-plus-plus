#!/bin/sh
# Build every reference probe from the committed sources.
#
# The 2026-12-25 exemption audit found that PREBUILT probe binaries can
# silently measure a different protocol than the committed probe sources
# (a pre-0.7.2 probe_per_line binary measured the SEEDED restart
# protocol and reported 59 false "reference stable" verdicts before the
# rebuild). Always build the probes from tools/*.cxx with this script;
# never adjudicate from a binary whose provenance you cannot see.
#
# Usage: tools/build-probes.sh <lexilla-src> <scintilla-src> [outdir]
#   <lexilla-src>  a Lexilla source tree with bin/liblexilla.a built
#                  (run `make` in its src/ directory first)
#   <scintilla-src> a Scintilla source tree (headers only)
#   [outdir]       where the probe binaries land (default: ./probes)
#
# Every probe takes word lists and the property string as literal argv
# strings, '@<path>' to load a file's CONTENTS (the campaign keyword
# lists are longer than some shells will pass as one argument), or '-'
# to leave the slot unset. The property string is 'key=value' pairs
# separated by ';'.
set -eu

LEXILLA="${1:?usage: build-probes.sh <lexilla-src> <scintilla-src> [outdir]}"
SCINTILLA="${2:?usage: build-probes.sh <lexilla-src> <scintilla-src> [outdir]}"
OUT="${3:-probes}"

HERE="$(cd "$(dirname "$0")" && pwd)"
LIB="$LEXILLA/bin/liblexilla.a"
test -f "$LIB" || {
	echo "missing $LIB — build it first: (cd $LEXILLA/src && make)" >&2
	exit 1
}

mkdir -p "$OUT"
for probe in probe_per_line probe_window probe_crlf probe_levels; do
	g++ -std=c++17 -O2 \
		-I "$HERE/reference-headers" \
		-I "$LEXILLA/include" \
		-I "$LEXILLA/test" \
		-I "$SCINTILLA/include" \
		"$HERE/$probe.cxx" "$LEXILLA/test/TestDocument.cxx" "$LIB" \
		-o "$OUT/$probe"
	echo "built $OUT/$probe"
done
g++ -std=c++17 -O2 \
	-I "$HERE/reference-headers" \
	-I "$LEXILLA/include" \
	-I "$LEXILLA/test" \
	-I "$SCINTILLA/include" \
	"$HERE/reference_dump.cpp" "$LEXILLA/test/TestDocument.cxx" "$LIB" \
	-o "$OUT/reference_dump"
echo "built $OUT/reference_dump"
