"""Create one desktop HTML file with no server or CDN dependency."""
from pathlib import Path
from base64 import b64encode

root = Path(__file__).resolve().parents[1]
web = root / 'web'
def url(file, mime):
    return 'data:'+mime+';base64,'+b64encode((web/file).read_bytes()).decode()
html=(web/'index.html').read_text()
html=html.replace('href="style.css"', 'href="'+url('style.css','text/css')+'"')
html=html.replace('"logo.svg"', '"'+url('logo.svg','image/svg+xml')+'"')
for script in ['icons','sample','storage','regions','viewport','iro','studio','shapes','painting','vectors','spatial','gestures','actions','pen','formats','layered','vectorio','cad','app']:
    html=html.replace('src="'+script+'.js"', 'src="'+url(script+'.js','text/javascript')+'"')
payload='window.bundledEngine="'+url('engine.wasm','application/wasm')+'";window.bundledLicenses="'+url('licenses.txt','text/plain')+'";'
for key in ['codecs','pdfcodec']:
    payload+='window.'+key+'URL="'+url(key+'.js','text/javascript')+'";'
html=html.replace('</head>', '<script>'+payload+'</script></head>')
(root/'build').mkdir(exist_ok=True)
(root/'build/SketchCraft.html').write_text(html)
