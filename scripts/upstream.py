"""Extract pinned library sources, excluding app shells, build patches and dev deps."""
import subprocess, shutil, os
from pathlib import Path

root = Path(__file__).resolve().parents[1] / '.upstream'
root.mkdir(exist_ok=True)
sources = [
 ('photocraft','2f52ef31641dea54bc5f570e4d40e70db5f8d977','photo',['geom','color','paint','raster']),
 ('craft-libs','639396c95ef94f4be56189eb83262a4ae8f3b884','craft',['geom','cms','tracked','ui-macros'])
]
manifest = '''[workspace]
resolver = "3"
members = ["craft-*","photo-*"]
[workspace.package]
edition = "2024"
rust-version = "1.95"
license = "MIT OR Apache-2.0"
repository = "https://github.com/storytold/craft-libs"
[workspace.lints.rust]
[workspace.dependencies]
serde = {version="1", features=["derive","rc"]}
rayon = "1"
kurbo = "0.13"
md5 = { package = "md-5", version = "0.10", default-features = false }
rustc-hash = "2.1.3"
'''
for repo,rev,short,crates in sources:
    source = Path(os.environ.get('SKETCH_CACHE',root / 'cache')).resolve() / repo
    def git(*args):
        return subprocess.check_output(['git',*args], cwd=source, text=True).strip()
    if not (source/'.git').exists():
        source.mkdir(parents=True,exist_ok=True)
        git('init','-q')
        git('remote','add','origin','https://github.com/storytold/'+repo+'.git')
        git('sparse-checkout','set',*['crates/'+c for c in crates])
        git('fetch','--depth=1','--filter=blob:none','origin',rev)
        git('checkout','-q','FETCH_HEAD')
    if git('rev-parse','HEAD') != rev or git('status','--porcelain'):
        raise SystemExit('Unexpected source revision or local edits in '+str(source))
    for c in crates:
        name = short+'-'+c
        dest = root/name
        origin = source/'crates'/c
        shutil.copytree(origin,dest,dirs_exist_ok=True,ignore=shutil.ignore_patterns('tests','benches','examples'))
        for f in ['LICENSE-MIT','LICENSE-APACHE','NOTICE']:
            if (source/f).is_file():
                shutil.copy(source/f, dest/f)
        cargo = (origin/'Cargo.toml').read_text().split('[dev-dependencies]')[0]
        if c=='cms':
            cargo+='\n[features]\nserde=["dep:serde"]\n'
        version='0.24.6' if short=='photo' else '0.1.0'
        (dest/'Cargo.toml').write_text(cargo.replace('version.workspace = true\nlicense',f'version = "{version}"\nlicense').replace('\nversion.workspace = true\n',f'\nversion = "{version}"\n'))
        package=('photocraft' if short=='photo' else 'craft')+'-'+c
        manifest+=f'{package} = {{path="{name}"}}\n'
(root/'Cargo.toml').write_text(manifest)
