import pathops
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from glyphs import font
import os
M=os.path.join(os.path.dirname(__file__),'..','fonts','Manrope-VF.ttf')
INK='#1C2360'; OR='#FF5B2E'; PAPER='#F6F4EF'
def glyph_path(ch,wght,size,x,y):
    f=font(M,wght); s=size/f['head'].unitsPerEm; g=f.getBestCmap()[ord(ch)]
    p=pathops.Path(); f.getGlyphSet()[g].draw(TransformPen(p.getPen(),(s,0,0,-s,x,y)))
    return p, f['hmtx'][g][0]*s
def rect(x0,y0,x1,y1):
    p=pathops.Path(); pen=p.getPen(); pen.moveTo((x0,y0)); pen.lineTo((x1,y0)); pen.lineTo((x1,y1)); pen.lineTo((x0,y1)); pen.closePath(); return p
def d(p):
    sp=SVGPathPen(None); p.draw(sp); return sp.getCommands()
def moved(p,dx,dy):
    q=pathops.Path(); p.draw(TransformPen(q.getPen(),(1,0,0,1,dx,dy))); return q
def split(p,shift,gap=0):
    b=p.bounds; cx=(b[0]+b[2])/2
    L=pathops.op(p,rect(b[0]-5,b[1]-5,cx-gap/2,b[3]+5),pathops.PathOp.INTERSECTION)
    R=pathops.op(p,rect(cx+gap/2,b[1]-5,b[2]+5,b[3]+5),pathops.PathOp.INTERSECTION)
    return moved(L,0,-shift), moved(R,0,shift)
def wordmark(text='typoglot',wght=800,size=100,split_index=3,shift=None,gap=0,track=-1.5,ink=INK,accent=OR):
    x=0; parts_ink=pathops.Path(); acc=None
    for i,ch in enumerate(text):
        p,adv=glyph_path(ch,wght,size,x,0)
        if i==split_index:
            sh=shift if shift is not None else size*0.045
            L,R=split(p,sh,gap); acc=L; parts_ink=pathops.op(parts_ink,R,pathops.PathOp.UNION)
        else:
            parts_ink=pathops.op(parts_ink,p,pathops.PathOp.UNION)
        x+=adv+track
    b=parts_ink.bounds; ab=acc.bounds if acc else b
    x0=min(b[0],ab[0]); y0=min(b[1],ab[1]); x1=max(b[2],ab[2]); y1=max(b[3],ab[3])
    return {'ink':d(moved(parts_ink,-x0,-y0)),'acc':d(moved(acc,-x0,-y0)) if acc else '','w':x1-x0,'h':y1-y0,'ink_c':ink,'acc_c':accent}
def symbol(wght=800,size=100,shift=None,gap=0):
    p,_=glyph_path('o',wght,size,0,0)
    sh=shift if shift is not None else size*0.06
    L,R=split(p,sh,gap)
    b=pathops.op(L,R,pathops.PathOp.UNION).bounds
    return {'L':d(moved(L,-b[0],-b[1])),'R':d(moved(R,-b[0],-b[1])),'w':b[2]-b[0],'h':b[3]-b[1]}
def wm_svg(w,pad=0,bg=None):
    W=w['w']+2*pad; H=w['h']+2*pad
    bgr=f'<rect width="{W:.1f}" height="{H:.1f}" fill="{bg}"/>' if bg else ''
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {W:.1f} {H:.1f}">{bgr}<g transform="translate({pad} {pad})"><path d="{w["ink"]}" fill="{w["ink_c"]}"/><path d="{w["acc"]}" fill="{w["acc_c"]}"/></g></svg>'
