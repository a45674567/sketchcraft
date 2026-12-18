"""Collect license texts from resolved dependencies, including target-specific crates."""
import json, subprocess, pathlib
root = pathlib.Path(__file__).resolve().parents[1]
manifest = json.loads(subprocess.check_output(['cargo','metadata','--offline','--locked','--format-version=1'],cwd=root))
with open(root/'web/licenses.txt','w') as out:
    out.write("SketchCraft 0.6 · Application MPL-2.0 · Rust engine MIT OR Apache-2.0\nhttps://github.com/a45674567/sketchcraft\n")
    for f in ['MPL-2.0','LICENSE-MIT','Apache-2.0']:
        out.write((root/f).read_text()+'\n')
    out.write("\niro.js 5.5.2 © 2016–2021 James Daniel, MPL-2.0 (above). Source https://github.com/jaames/iro.js/tree/v5.5.2\n")
    out.write((root/'docs/iro-notices.txt').read_text())
    out.write((root/'build/codecs.txt').read_text())
    seen=set()
    for package in manifest['packages']:
        directory=pathlib.Path(package['manifest_path']).parent
        if directory==root:continue
        out.write('\n'+package['name']+' '+package['version']+' '+str(package['license'])+'\n')
        for p in sorted(directory.iterdir()):
            if p.is_file() and p.name.upper().startswith(('LICENSE','COPYING','NOTICE','UNLICENSE')):
                text=p.read_text(errors='replace')
                if text not in seen:
                    out.write(text+'\n')
                    seen.add(text)
