import sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
_cache={}
def font(path,wght):
    k=(path,wght)
    if k not in _cache:
        f=TTFont(path); 
        axes={a.axisTag for a in f['fvar'].axes}
        loc={'wght':wght}
        if 'opsz' in axes: loc['opsz']=32
        _cache[k]=instancer.instantiateVariableFont(f,loc)
    return _cache[k]
def text_path(text,path,wght,size,x=0,y=0,tracking=0):
    """returns (svg path d, advance width) baseline at y"""
    f=font(path,wght); upm=f['head'].unitsPerEm; s=size/upm
    cmap=f.getBestCmap(); gs=f.getGlyphSet(); hmtx=f['hmtx']
    ds=[]; cx=x
    for ch in text:
        g=cmap[ord(ch)]
        pen=SVGPathPen(gs)
        tp=TransformPen(pen,(s,0,0,-s,cx,y))
        gs[g].draw(tp); ds.append(pen.getCommands())
        cx+=hmtx[g][0]*s+tracking
    return ' '.join(ds), cx-x-tracking
