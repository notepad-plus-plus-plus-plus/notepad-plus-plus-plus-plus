// PropertyNames parity probe for notepadrust-syntax.
//
// Dumps every catalogue lexer's PropertyNames() (the \n-joined option
// names, in the reference's definition order) as one record per line:
//     <lexer-name>\t<name>\t<name>...
// with the value's newlines escaped as tabs so each record is a single
// line. tools/property_names_dump.py-adjacent golden:
// crates/syntax/tests/property_names.txt, compared by
// crates/syntax/tests/property_names.rs.

#include <cstdio>
#include <cstring>

#include "ILexer.h"
#include "Lexilla.h"

int main() {
	const int count = GetLexerCount();
	for (int i = 0; i < count; i++) {
		char name[100] = {0};
		GetLexerName(i, name, sizeof(name));
		Scintilla::ILexer5 *plexer = CreateLexer(name);
		if (!plexer) {
			printf("%s\t<null>\n", name);
			continue;
		}
		const char *names = plexer->PropertyNames();
		printf("%s\t", name);
		if (names != nullptr) {
			for (const char *p = names; *p; p++) {
				putchar(*p == '\n' ? '\t' : *p);
			}
		}
		printf("\n");
		plexer->Release();
	}
	return 0;
}
