#!/usr/bin/env python3
"""Regenerate the GetLexerFactory thunk table in syntax-cabi/src/lib.rs.

The catalogue in crates/syntax/src/lib.rs has one entry per `catalogue.add`
call; GetLexerFactory needs one zero-arg thunk per entry (a C function
pointer cannot carry state, so the index must be baked into each thunk).
This script counts the catalogue adds and rewrites the factory_thunks!
invocation and the THUNKS table in syntax-cabi/src/lib.rs to match.

Usage: python3 gen_factory_thunks.py <path-to-repo-root>
"""

import re
import sys


def main() -> None:
    repo = sys.argv[1]
    catalogue_path = f"{repo}/crates/syntax/src/lib.rs"
    cabi_path = f"{repo}/crates/syntax-cabi/src/lib.rs"

    catalogue = open(catalogue_path).read()
    count = len(re.findall(r"^\s*catalogue\.add\(", catalogue, re.M))
    if count == 0:
        sys.exit("no catalogue.add calls found")

    cabi = open(cabi_path).read()

    # Rewrite the factory_thunks! invocation.
    invocation = "factory_thunks!(\n" + "".join(
        f"    factory_{i} = {i},\n" for i in range(count)
    ) + ");"
    cabi, n_inv = re.subn(
        r"factory_thunks!\(\n(?:\s*factory_\d+ = \d+,\n)+\);",
        invocation,
        cabi,
    )

    # Rewrite the THUNKS array (declaration and initialiser).
    cabi = cabi.replace(
        "[LexerFactoryFunction; 18]",
        f"[LexerFactoryFunction; {count}]",
    )
    names = "".join(
        f"        factory_{i},\n" for i in range(count)
    )
    cabi, n_tab = re.subn(
        r"const THUNKS: \[LexerFactoryFunction; \d+\] = \[\n[\s\S]*?\];",
        f"const THUNKS: [LexerFactoryFunction; {count}] = [\n{names}    ];",
        cabi,
    )

    if n_inv != 1 or n_tab != 1:
        sys.exit(f"pattern mismatch: invocation={n_inv} table={n_tab}; aborting without write")

    open(cabi_path, "w").write(cabi)
    print(f"regenerated factory thunks for {count} catalogue entries")


if __name__ == "__main__":
    main()
