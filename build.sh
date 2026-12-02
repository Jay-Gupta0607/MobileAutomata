#!/bin/sh
# Builds the WebAssembly engines and the whole site in docs/ (what GitHub Pages serves):
#   docs/index.html            the index of the simulators, with a live embedding demo   (from site/index.html)
#   docs/embed.js              the host-side embedding API                                (from site/embed.js)
#   docs/kit/*                 vendored Mobility Matters visual kit                       (from site/kit/*)
#   docs/docs.html             interactive flowcharts page                                (from site/docs.html)
#   docs/how-it-works.html     alias copy of docs/docs.html
#   docs/workbench/index.html  the colour-exploration workbench, kit & engine inlined     (from workbench/site/index.html)
#   docs/dma/index.html        the DMA simulator, kit & engine inlined                    (from dma/site/index.html)
#   docs/treasure/index.html   the treasure hunt simulator, kit & engine inlined          (from treasure/site/index.html)
# and, for serving the source pages over HTTP, workbench/site/game.wasm, dma/site/dma.wasm and treasure/site/treasure.wasm
# (plus workbench/site/standalone.html, git-ignored).
# Needs Rust 1.78+ with `rustup target add wasm32-unknown-unknown`, sh and python3.
set -e
cd "$(dirname "$0")"
cargo build --release --lib --target wasm32-unknown-unknown -p game-wasm -p dma-wasm -p treasure-wasm  # --lib: the command-line tool is native only
cp target/wasm32-unknown-unknown/release/game_wasm.wasm workbench/site/game.wasm
cp target/wasm32-unknown-unknown/release/dma_wasm.wasm dma/site/dma.wasm
cp target/wasm32-unknown-unknown/release/treasure_wasm.wasm treasure/site/treasure.wasm
python3 - <<'PY'
import base64, os, re, shutil

KIT_DIR = 'site/kit'

def bundle_js(text):
    text = re.sub(r'^\s*import\s*\{([^}]+)\}\s*from\s*["\'][^"\']+["\'];?\s*$',
                  r'const {\1} = __KIT;', text, flags=re.M)
    exports = []
    def repl_fn(m):
        exports.append(m.group(2))
        return f'{m.group(1) or ""}function {m.group(2)}'
    def repl_const(m):
        exports.append(m.group(1))
        return f'const {m.group(1)}'
    text = re.sub(r'^export\s+(async\s+)?function\s+(\w+)', repl_fn, text, flags=re.M)
    text = re.sub(r'^export\s+const\s+(\w+)', repl_const, text, flags=re.M)
    ret = ', '.join(exports)
    return f'(() => {{\n{text}\nObject.assign(__KIT, {{ {ret} }});\n}})();'

def expand_kit(html):
    def repl(m):
        name = m.group(1).strip()
        path = os.path.join(KIT_DIR, name)
        assert os.path.isfile(path), f'missing kit file: {path}'
        text = open(path, encoding='utf-8', newline='').read().replace('\r\n', '\n')
        if name.endswith('.js'):
            return bundle_js(text)
        return text
    return re.sub(r'/\*@kit:([^*]+)\*/', repl, html)

def inline(page, wasm, outs):
    html = open(page, encoding='utf-8', newline='').read()  # utf-8 explicitly: the default codec on Windows is not
    html = expand_kit(html)
    if wasm is not None:
        b64 = base64.b64encode(open(wasm, 'rb').read()).decode()
        marker = 'const WASM_B64 = null;'
        assert html.count(marker) == 1, page
        html = html.replace(marker, 'const WASM_B64 = "%s";' % b64)
    for path in outs:
        os.makedirs(os.path.dirname(path) or '.', exist_ok=True)
        open(path, 'w', encoding='utf-8', newline='').write(html)
        print('%s written, %d KB' % (path, len(html) // 1024))

inline('workbench/site/index.html', 'workbench/site/game.wasm', ['workbench/site/standalone.html', 'docs/workbench/index.html'])
inline('dma/site/index.html', 'dma/site/dma.wasm', ['docs/dma/index.html'])
inline('treasure/site/index.html', 'treasure/site/treasure.wasm', ['docs/treasure/index.html'])
inline('site/index.html', None, ['docs/index.html'])

shutil.copyfile('site/embed.js', 'docs/embed.js')
print('docs/embed.js copied')

if os.path.isdir('docs/kit'):
    shutil.rmtree('docs/kit')
shutil.copytree(KIT_DIR, 'docs/kit')
print('docs/kit copied')

for extra in ('docs.css', 'docs.js'):
    src = os.path.join('site', extra)
    if os.path.isfile(src):
        shutil.copyfile(src, os.path.join('docs', extra))
        print(f'docs/{extra} copied')

if os.path.isfile('site/docs.html'):
    for dst in ('docs/docs.html', 'docs/how-it-works.html'):
        shutil.copyfile('site/docs.html', dst)
        print(f'{dst} copied')
PY
