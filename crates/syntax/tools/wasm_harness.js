// Node harness for the wasm32-unknown-unknown parity build.
//
//   node tools/wasm_harness.js <wasm-file> <expected-table>
//
// Instantiates the example, walks the corpus exports and compares every
// per-lexer checksum against the committed expected table (the same
// table the host parity test asserts).
const fs = require("fs");
const path = process.argv[2];
const expectedPath = process.argv[3];

const expected = fs.readFileSync(expectedPath, "utf8")
    .split("\n").filter((l) => l.trim().length > 0)
    .map((l) => { const i = l.indexOf(" "); return [l.slice(0, i), l.slice(i + 1)]; });

fs.promises.readFile(path).then((bytes) =>
    WebAssembly.instantiate(bytes, {})
).then(({ instance }) => {
    const { count, checksum_at } = instance.exports;
    const total = count();
    if (total !== expected.length) {
        console.error(`harness FAIL: wasm exports ${total} docs, table has ${expected.length}`);
        process.exit(1);
    }
    let bad = 0;
    for (let i = 0; i < total; i++) {
        const got = (checksum_at(i) >>> 0).toString(16).padStart(8, "0");
        if (got !== expected[i][1]) {
            console.error(`harness FAIL: ${expected[i][0]} wasm ${got} != ${expected[i][1]}`);
            bad++;
        }
    }
    if (bad > 0) {
        console.error(`harness FAIL: ${bad}/${total} lexers diverged`);
        process.exit(1);
    }
    console.log(`wasm parity PASS: ${total}/${total} lexers byte-identical to the host table`);
}).catch((e) => {
    console.error(`harness FAIL: ${e}`);
    process.exit(1);
});
