#!/bin/sh
# Builds both WebAssembly engines and the whole site in docs/ (what GitHub Pages serves):
#   docs/index.html            the index of the simulators, with a live embedding demo   (from site/index.html)
#   docs/embed.js              the host-side embedding API                                (from site/embed.js)
#   docs/workbench/index.html  the colour-exploration workbench, engine inlined          (from workbench/site/index.html)
#   docs/dma/index.html        the DMA simulator, engine inlined                         (from dma/site/index.html)
# and, for serving the source pages over HTTP, workbench/site/game.wasm and dma/site/dma.wasm
# (plus workbench/site/standalone.html, git-ignored).
# Needs Rust 1.78+ with `rustup target add wasm32-unknown-unknown`, sh and python3.
set -e
cd "$(dirname "$0")"
cargo build --release --lib --target wasm32-unknown-unknown -p game-wasm -p dma-wasm  # --lib: the command-line tool is native only
cp target/wasm32-unknown-unknown/release/game_wasm.wasm workbench/site/game.wasm
cp target/wasm32-unknown-unknown/release/dma_wasm.wasm dma/site/dma.wasm
python3 - <<'PY'
import base64, os, shutil
def inline(page, wasm, outs):
    html = open(page, encoding='utf-8', newline='').read()  # utf-8 explicitly: the default codec on Windows is not
    b64 = base64.b64encode(open(wasm, 'rb').read()).decode()
    marker = 'const WASM_B64 = null;'
    assert html.count(marker) == 1, page
    out = html.replace(marker, 'const WASM_B64 = "%s";' % b64)
    for path in outs:
        os.makedirs(os.path.dirname(path), exist_ok=True)
        open(path, 'w', encoding='utf-8', newline='').write(out)
        print('%s written, %d KB' % (path, len(out) // 1024))
inline('workbench/site/index.html', 'workbench/site/game.wasm', ['workbench/site/standalone.html', 'docs/workbench/index.html'])
inline('dma/site/index.html', 'dma/site/dma.wasm', ['docs/dma/index.html'])
for src, dst in (('site/index.html', 'docs/index.html'), ('site/embed.js', 'docs/embed.js')):
    shutil.copyfile(src, dst)
    print(dst, 'copied')
PY
