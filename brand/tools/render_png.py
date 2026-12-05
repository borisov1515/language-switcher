"""PNG, ICO и соцкартинки из SVG: python3 brand/tools/render_png.py [имя]. Нужны Playwright (node) и Pillow."""
import json, os, subprocess, sys
from PIL import Image
T=os.path.dirname(os.path.abspath(__file__)); B=os.path.dirname(T)
N=sys.argv[1] if len(sys.argv)>1 else 'typoglot'
d=json.load(open(T+'/dims.json')); jobs=[]
for z in [16,20,24,32,40,48,64,128,256,512,1024]:
    src=f'{B}/icon/{N}-app-icon-small.svg' if z<=32 else f'{B}/icon/{N}-app-icon.svg'
    jobs.append({'src':src,'out':f'{B}/icon/{N}-app-icon-{z}.png','w':z,'h':z})
for k in ['color','inverse','mono-ink','mono-white']:
    w,h=d['wordmark']; jobs.append({'src':f'{B}/logo/{N}-wordmark-{k}.svg','out':f'{B}/logo/{N}-wordmark-{k}.png','w':1200,'h':round(h*1200/w)})
    w,h=d['symbol']; jobs.append({'src':f'{B}/logo/{N}-symbol-{k}.svg','out':f'{B}/logo/{N}-symbol-{k}.png','w':round(w*512/h),'h':512})
# social templates: logo inlined
wm=open(f'{B}/logo/{N}-wordmark-inverse.svg').read()
import re
wm=re.sub(r'width="[\d.]+" height="[\d.]+"','width="100%"',wm,count=1)
ic=re.sub(r'width="[\d.]+" height="[\d.]+"','width="100%" height="100%"',open(f'{B}/icon/{N}-app-icon.svg').read(),count=1)
for tpl,out,w,h in [('og.html',f'{N}-og-1200x630.png',1200,630),('github.html',f'{N}-github-1280x640.png',1280,640),('avatar.html',f'{N}-avatar-400.png',400,400)]:
    html=open(f'{T}/social/{tpl}').read().replace('{{WORDMARK}}',wm).replace('{{ICON}}',ic).replace('{{DOMAIN}}',N+'.com')
    p=f'{T}/social/_{tpl}'; open(p,'w').write(html); jobs.append({'html':p,'out':f'{B}/social/{out}','w':w,'h':h})
json.dump(jobs,open(T+'/_jobs.json','w'))
subprocess.run(['node',T+'/render.js',T+'/_jobs.json'],check=True)
for f in os.listdir(T+'/social'):
    if f.startswith('_'): os.remove(f'{T}/social/{f}')
os.remove(T+'/_jobs.json')
ims=[Image.open(f'{B}/icon/{N}-app-icon-{z}.png').convert('RGBA') for z in [16,24,32,48,64,256]]
ims[-1].save(f'{B}/icon/{N}.ico',sizes=[(z,z) for z in [16,24,32,48,64,256]],append_images=ims[:-1])
print('ok')
