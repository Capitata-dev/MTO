"""Collects the license texts of the libraries inside the FFmpeg we ship.

    python -I scripts/ffmpeg-licenses.py

FFmpeg-Builds links them into ffmpeg.exe but puts only FFmpeg's own license in
its zip. This reads which build scripts/fetch-ffmpeg.ps1 is pinned to, asks the
build scripts of that very build which sources they used, and takes the license
files from those exact commits. Run it when the pinned build changes and commit
the result, third_party/licenses/ffmpeg-libraries.txt; fetch-ffmpeg.ps1 refuses
to go on with a file made for another build.

It needs git (with its bash) and cargo, and downloads only what it reads. A
library whose license files it cannot find stops it: name them in ONLY or MORE.
"""
import json, os, re, shutil, stat, subprocess, sys, tempfile, urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'third_party/licenses/ffmpeg-libraries.txt'
APACHE = ROOT / 'third_party/licenses/Apache-2.0.txt'
VARIANT = ['win64', 'lgpl', '9.1']

# Built, but nothing in ffmpeg.exe uses it: only rubberband does, which is off in
# an LGPL build (chromaprint is built with kissfft). FFTW is GPL, so check this again.
NOT_LINKED = {'fftw3'}

LICENSE_FILE = re.compile(r'^(licen[sc]e|copying|copyright|notice|patents)([._-][^/]*)?$', re.I)

# Where the files at the top are not the right ones: programs, tests or build
# tools under other terms, or the GPL side of a choice of licenses.
ONLY = {
    'cairo': ['COPYING', 'COPYING-LGPL-2.1', 'COPYING-MPL-1.1'],
    'FFmpeg': ['LICENSE.md'],   # the LGPL 3.0 is shipped as LICENSE.txt
    'freetype': ['LICENSE.TXT', 'docs/FTL.TXT', 'src/bdf/README', 'src/pcf/README'],
    'game-music-emu': ['license.txt', 'gme/ext/LICENSE'],
    'gnulib': ['doc/COPYING.LESSERv2'],
    'libffi': ['LICENSE'],
    'libiconv': ['COPYING.LIB'],
    'mingw-w64': ['COPYING.MinGW-w64-runtime/COPYING.MinGW-w64-runtime.txt', 'mingw-w64-libraries/winpthreads/COPYING'],
    'nv-codec-headers': ['include/ffnvcodec/dynlink_loader.h', 'include/ffnvcodec/nvEncodeAPI.h'],
    'rav1e': ['LICENSE', 'PATENTS'],
    'snappy': ['COPYING'],
    'xz': ['COPYING', 'COPYING.0BSD'],
    'zstd': ['LICENSE'],
}
# Code from elsewhere inside a library's own source.
MORE = {
    'aom': ['third_party/fastfeat/LICENSE', 'third_party/libyuv/LICENSE', 'third_party/x86inc/LICENSE'],
    'chromaprint': ['src/3rdparty/kissfft/COPYING', 'src/3rdparty/kissfft/LICENSES/BSD-3-Clause'],
    'curl': ['LICENSES/ISC.txt', 'LICENSES/BSD-4-Clause-UC.txt'],
    'kvazaar': ['src/threadwrapper/LICENSE'],
    'LCEVCdec': ['licenses/fmt/LICENSE', 'licenses/nlohmann_json/LICENSE.MIT'],
    'libbluray': ['contrib/asm/LICENSE.txt'],
    'libpsl': ['src/LICENSE.chromium'],
    'libvpx': ['third_party/libyuv/LICENSE', 'third_party/nalloc/LICENSE', 'third_party/x86inc/LICENSE'],
    'libzmq': ['external/sha1/license.txt', 'external/wepoll/license.txt'],
    'openal-soft': ['fmt-11.2.0/LICENSE', 'gsl/LICENSE'],
    'opencore-amr': ['opencore/NOTICE'],
    'openmpt': ['include/minimp3/LICENSE', 'include/miniz/LICENSE', 'src/mpt/LICENSE.BSD-3-Clause.txt', 'src/mpt/LICENSE.BSL-1.0.txt'],
    'SDL': ['src/hidapi/LICENSE-bsd.txt', 'src/video/yuv2rgb/LICENSE'],
    'shaderc': ['third_party/LICENSE.glslang', 'third_party/LICENSE.spirv-tools'],
    'SVT-AV1': ['third_party/fastfeat/LICENSE', 'third_party/safestringlib/LICENSE'],
    'vvenc': ['thirdparty/nlohmann_json/LICENSE.MIT', 'thirdparty/simde/COPYING'],
}
# Submodules that end up in the library.
SUBMODULES = {
    'glib': [('subprojects/gvdb', 'https://github.com/GNOME/gvdb.git')],
    'libjxl': [('third_party/highway', 'https://github.com/google/highway.git')],
    'libplacebo': [('3rdparty/glad', 'https://github.com/Dav1dde/glad.git'),
                   ('3rdparty/fast_float', 'https://github.com/fastfloat/fast_float.git')],
    'mbedtls': [('tf-psa-crypto', 'https://github.com/Mbed-TLS/TF-PSA-Crypto.git')],
    'zimg': [('graphengine', 'https://github.com/sekrit-twc/graphengine.git')],
}
# Rust libraries: the package whose dependencies are linked in.
RUST = {'rav1e': 'rav1e', 'librsvg': 'librsvg-c'}
# Crates published without a license file. "MIT OR Apache-2.0": we take Apache-2.0.
CRATE_TEXT = {
    'av-metrics': 'https://raw.githubusercontent.com/rust-av/av-metrics/master/LICENSE',
    'selectors': 'third_party/licenses/MPL-2.0.txt',
}

ENUMERATE = r'''
cd "$1"; shift; TARGET=$1; VARIANT=$2
source util/vars.sh "$@" >/dev/null 2>&1; source util/dl_functions.sh; source "variants/$TARGET-$VARIANT.sh"
for a in "${ADDINS[@]}"; do source "addins/$a.sh"; done
find scripts.d -name '*.sh' | sort | while read -r f; do (
  source "$f" >/dev/null 2>&1; ffbuild_enabled >/dev/null 2>&1 || exit 0
  for v in $(compgen -v SCRIPT_REPO); do s=${v#SCRIPT_REPO}; c=SCRIPT_COMMIT$s; r=SCRIPT_REV$s
    echo "SOURCE|$f|${!v}|${!c}${!r}"; done
); done
'''


def run(*args, **kw):
    r = subprocess.run(args, capture_output=True, text=True, encoding='utf-8', errors='replace', timeout=300,
                       env=dict(os.environ, GIT_TERMINAL_PROMPT='0'), **kw)
    if r.returncode:
        raise RuntimeError(f"{' '.join(map(str, args))[:200]}\n{r.stderr[-400:]}")
    return r.stdout


def get(url):
    with urllib.request.urlopen(url, timeout=60) as r:
        return r.read().decode('utf-8', 'replace')


class Source:
    """One commit of a repository, fetched without its files until they are read."""

    def __init__(self, base, name, url, commit):
        self.name, self.url, self.commit = name, url, commit
        self.dir = base / re.sub(r'[^\w.-]', '_', f'{name}-{commit[:12]}')
        self.dir.mkdir()
        g = self.git
        g('init', '-q')
        for k, v in {'core.autocrlf': 'false', 'core.repositoryformatversion': '1', 'extensions.partialClone': 'origin',
                     'remote.origin.url': url, 'remote.origin.promisor': 'true',
                     'remote.origin.partialclonefilter': 'blob:none'}.items():
            g('config', k, v)
        g('fetch', '-q', '--depth', '1', '--filter=blob:none', 'origin', commit)
        self.tree = {}
        for line in g('ls-tree', '-r', 'FETCH_HEAD').splitlines():
            meta, path = line.split('\t', 1)
            self.tree[path] = meta.split()[2]

    def git(self, *a):
        return run('git', '-C', str(self.dir), *a)

    def texts(self):
        paths = ONLY.get(self.name)
        if paths is None:
            paths = [p for p in self.tree if LICENSE_FILE.match(p)] + MORE.get(self.name, [])
        if not paths:
            raise RuntimeError(f'{self.name}: no license file found')
        out = []
        for p in paths:
            if p not in self.tree:
                raise RuntimeError(f'{self.name}: {p} is gone')
            t = self.git('show', f'FETCH_HEAD:{p}')
            if p.endswith('.h'):   # the license is the comment at the top
                t = re.search(r'/\*(.*?)\*/', t, re.S).group(1)
                t = re.sub(r'(?m)^ ?\* ?', '', t)
            out.append(t)
        return out


def crates(src, package):
    src.git('checkout', '-q', 'FETCH_HEAD')
    meta = json.loads(run('cargo', 'metadata', '--locked', '--format-version', '1', '--filter-platform',
                          'x86_64-pc-windows-gnu', '--manifest-path', str(src.dir / 'Cargo.toml')))
    pkgs = {p['id']: p for p in meta['packages']}
    nodes = {n['id']: n for n in meta['resolve']['nodes']}
    todo, seen = [p['id'] for p in meta['packages'] if p['name'] == package and not p['source']], set()
    if not todo:
        raise RuntimeError(f'{src.name}: no package {package}')
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])
                 and not any('proc-macro' in t['kind'] for t in pkgs[d['pkg']]['targets'])]
    missing = []
    for i in seen:
        p = pkgs[i]
        if not p['source']:
            continue
        files = sorted(f for f in Path(p['manifest_path']).parent.iterdir()
                       if f.is_file() and re.match(r'(licen[sc]e|copying|copyright|notice|unlicense)', f.name, re.I))
        texts = [f.read_text('utf-8', 'replace') for f in files]
        if not texts and p['name'] in CRATE_TEXT:
            where = CRATE_TEXT[p['name']]
            texts = [get(where) if where.startswith('https:') else (ROOT / where).read_text('utf-8')]
        if not texts and 'Apache-2.0' in (p['license'] or ''):
            texts = [APACHE.read_text('utf-8')]
        if not texts:
            missing.append(f"crate {p['name']} {p['version']} ({p['license']}, {p['repository']}): no license file; add it to CRATE_TEXT")
            continue
        yield f"{p['name']} {p['version']} (Rust crate, {p['license']}) - {p['repository'] or 'https://crates.io/crates/' + p['name']}", texts
    if missing:
        raise RuntimeError('\n'.join(missing))


def main():
    pin = (ROOT / 'scripts/fetch-ffmpeg.ps1').read_text('utf-8')
    tag, zip_name, commit = (re.search(rf"(?m)^\${k} = '([^']+)'", pin).group(1) for k in ('tag', 'zip', 'commit'))
    if '-'.join(VARIANT[:2]) not in zip_name or not zip_name.endswith(f'-{VARIANT[2]}.zip'):
        sys.exit(f'VARIANT does not match {zip_name}')
    tmp = Path(tempfile.mkdtemp(prefix='mto-ffmpeg-licenses-'))
    try:
        builds = tmp / 'builds'
        run('git', '-c', 'core.autocrlf=false', '-c', 'advice.detachedHead=false', 'clone', '-q', '--depth', '1',
            '--branch', tag, 'https://github.com/BtbN/FFmpeg-Builds.git', str(builds))
        bash = 'bash'
        if os.name == 'nt':   # not the bash of WSL
            bash = str(Path(run('git', '--exec-path').strip()).parents[2] / 'bin/bash.exe')
        listed = run(bash, '-c', ENUMERATE, 'enumerate', builds.as_posix(), *VARIANT)
        sources, lame = {}, None
        for line in listed.splitlines():
            if not line.startswith('SOURCE|'):
                continue
            _, script, url, rev = line.split('|')
            if '/svn/' in url:
                if 'lame' not in url or lame:
                    raise RuntimeError(f'{url}: only LAME is expected in Subversion')
                lame = (url, rev)
                continue
            name = url.split('/p/')[1].split('/')[0] if '/p/' in url else url.rstrip('/').rsplit('/', 1)[1].removesuffix('.git')
            if name not in NOT_LINKED:
                sources[(url, rev)] = name
        if len(sources) < 80 or not lame:
            raise RuntimeError(f'only {len(sources)} sources found: did FFmpeg-Builds change its scripts?')
        sources[('https://github.com/FFmpeg/FFmpeg.git', full_commit(commit))] = 'FFmpeg'
        sources[('https://github.com/frida/proxy-libintl.git', 'refs/tags/' + libintl())] = 'proxy-libintl'

        def one(item):
            (url, rev), name = item
            s = Source(tmp, name, url, rev)
            got = [(f'{name} - {url.removesuffix(".git")} ({rev.removeprefix("refs/tags/")[:12]})', s.texts())]
            for path, sub_url in SUBMODULES.get(name, []):
                sub = Source(tmp, path.rsplit('/', 1)[-1], sub_url, s.tree[path])
                got.append((f'{sub.name}, in {name} - {sub_url.removesuffix(".git")} ({sub.commit[:12]})', sub.texts()))
            if name in RUST:
                got += crates(s, RUST[name])
            return got

        with ThreadPoolExecutor(16) as pool:
            jobs = [pool.submit(one, item) for item in sources.items()]
        failed = [str(j.exception()) for j in jobs if j.exception()]
        if failed:
            raise SystemExit('\n'.join(failed))
        entries = [e for j in jobs for e in j.result()]
        url, rev = lame
        entries.append((f'LAME - {url} (r{rev})', [get(f'{url}/{f}?p={rev}') for f in ('COPYING', 'LICENSE')]))
        gcc = re.search(r'(?m)^CT_GCC_VERSION="([\d.]+)"', (builds / 'images/base-win64/ct-ng-config').read_text('utf-8')).group(1)
        entries.append((f'GCC runtime libraries {gcc} (GPL 3.0 with the exception below; the GPL is in GPL-3.0.txt) - https://gcc.gnu.org',
                        [get(f'https://raw.githubusercontent.com/gcc-mirror/gcc/releases/gcc-{gcc}/COPYING.RUNTIME')]))
        entries.append(('The Rust standard library (MIT OR Apache-2.0) - https://github.com/rust-lang/rust', [APACHE.read_text('utf-8')]))
    finally:
        def writable(f, p, _):
            os.chmod(p, stat.S_IWRITE)
            f(p)
        shutil.rmtree(tmp, onexc=writable)

    groups = {}
    for title, texts in sorted(entries, key=lambda e: e[0].lower()):
        for t in texts:
            t = '\n'.join(x.rstrip() for x in t.replace('\r\n', '\n').replace('\f', '').split('\n')).strip('\n').lstrip('\ufeff')
            g = groups.setdefault(' '.join(t.split()), (t, []))
            if title not in g[1]:
                g[1].append(title)
    out = [f'Licenses of the libraries inside ffmpeg.exe\n\nBuild: {zip_name}\n\n'
           'FFmpeg itself is under the GNU Lesser General Public License 3.0 or later, in\n'
           'LICENSE.txt. The build includes the libraries below, each under its own license.\n'
           'Portions of this software are copyright The FreeType Project (www.freetype.org).\n']
    for text, titles in groups.values():
        out.append(f"\n{'=' * 80}\n" + '\n'.join('  ' + t for t in titles) + f"\n{'-' * 80}\n\n{text}\n")
    OUT.write_text(''.join(out), 'utf-8', newline='\n')
    print(f'wrote {OUT.relative_to(ROOT).as_posix()} ({len({e[0] for e in entries})} components, {len(groups)} texts)')


def full_commit(short):
    return json.loads(get(f'https://api.github.com/repos/FFmpeg/FFmpeg/commits/{short}'))['sha']


def libintl():
    return '0.5'   # glib's subprojects/proxy-libintl.wrap


if __name__ == '__main__':
    main()
