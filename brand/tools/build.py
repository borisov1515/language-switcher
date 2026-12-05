"""Логотип и значок из шрифта Manrope: python3 brand/tools/build.py [имя]. Нужны fonttools и skia-pathops."""
import os, json, sys, math, pathops
sys.path.insert(0, os.path.dirname(__file__))
from logo import *
NAME=sys.argv[1] if len(sys.argv)>1 else 'typoglot'
OUT=os.path.join(os.path.dirname(__file__),'..'); os.makedirs(OUT+'/logo',exist_ok=True); os.makedirs(OUT+'/icon',exist_ok=True); os.makedirs(OUT+'/social',exist_ok=True)
INK='#16181D'; OR='#FF5B2E'; PAPER='#F6F4EF'; WHITE='#FFFFFF'
def save(p,s): open(f'{OUT}/{p}','w').write(s)
def svgdoc(W,H,body,title):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W:.1f} {H:.1f}" width="{W:.0f}" height="{H:.0f}" role="img" aria-label="{title}"><title>{title}</title>{body}</svg>\n'
si=NAME.index('o')
# wordmark
wm=wordmark(NAME,800,100,si,6,3,-1.5)
W,H=wm['w'],wm['h']
variants={'color':(INK,OR),'inverse':(PAPER,OR),'mono-ink':(INK,INK),'mono-white':(WHITE,WHITE)}
for k,(c1,c2) in variants.items():
    save(f'logo/{NAME}-wordmark-{k}.svg',svgdoc(W,H,f'<path d="{wm["ink"]}" fill="{c1}"/><path d="{wm["acc"]}" fill="{c2}"/>',NAME.capitalize()))
# symbol (glyph based)
s=symbol(800,100,9,4)
for k,(c1,c2) in variants.items():
    save(f'logo/{NAME}-symbol-{k}.svg',svgdoc(s['w'],s['h'],f'<path d="{s["L"]}" fill="{c2}"/><path d="{s["R"]}" fill="{c1}"/>',NAME.capitalize()+' symbol'))
# geometric small symbol: thicker ring for <=24px
def ring_half(cx,cy,R,r,side,gap):
    # half annulus via pathops: circle(R)-circle(r) intersect half-plane
    def circ(rad):
        p=pathops.Path(); pen=p.getPen(); k=0.5522847498*rad
        pen.moveTo((cx+rad,cy)); pen.curveTo((cx+rad,cy+k),(cx+k,cy+rad),(cx,cy+rad)); pen.curveTo((cx-k,cy+rad),(cx-rad,cy+k),(cx-rad,cy)); pen.curveTo((cx-rad,cy-k),(cx-k,cy-rad),(cx,cy-rad)); pen.curveTo((cx+k,cy-rad),(cx+rad,cy-k),(cx+rad,cy)); pen.closePath(); return p
    a=pathops.op(circ(R),circ(r),pathops.PathOp.DIFFERENCE)
    hp=rect(cx-R-1,cy-R-1,cx-gap/2,cy+R+1) if side=='L' else rect(cx+gap/2,cy-R-1,cx+R+1,cy+R+1)
    return pathops.op(a,hp,pathops.PathOp.INTERSECTION)
def icon_svg(size_class):
    # app icon on 1024 grid: ink squircle-ish rounded rect, symbol centered
    if size_class=='small':
        R,r,gap,sh=330,170,44,52   # thick for 16-24px
        L=moved(ring_half(512,512,R,r,'L',gap),0,-sh); Rr=moved(ring_half(512,512,R,r,'R',gap),0,sh)
        bg=f'<rect width="1024" height="1024" rx="200" fill="{INK}"/>'
    else:
        sc=600/max(s['w'],s['h']); 
        tx=(1024-s['w']*sc)/2; ty=(1024-s['h']*sc)/2
        return svgdoc(1024,1024,f'<rect width="1024" height="1024" rx="228" fill="{INK}"/><g transform="translate({tx:.2f} {ty:.2f}) scale({sc:.4f})"><path d="{s["L"]}" fill="{OR}"/><path d="{s["R"]}" fill="{PAPER}"/></g>',NAME.capitalize()+' app icon')
    return svgdoc(1024,1024,bg+f'<path d="{d(L)}" fill="{OR}"/><path d="{d(Rr)}" fill="{PAPER}"/>',NAME.capitalize()+' app icon (small sizes)')
save(f'icon/{NAME}-app-icon.svg',icon_svg('large'))
save(f'icon/{NAME}-app-icon-small.svg',icon_svg('small'))
json.dump({'wordmark':[W,H],'symbol':[s['w'],s['h']]},open(OUT+'/tools/dims.json','w'))
print('ok',W,H,s['w'],s['h'])
