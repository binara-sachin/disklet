#!/usr/bin/env python3
"""Render docs/assets/demo.gif from the app's own text frames.

Usage: python3 scripts/render-demo.py <fresh demo fixture dir> docs/assets/demo.gif [binary]

Needs Pillow and a debug build (release builds never remove files in scripted
runs); the binary defaults to ./target/debug/disklet. The fixture must come from
`scripts/gen-fixture.py demo`; the last steps DELETE three folders inside it,
so never point this at anything else. Colours are approximated from the text.
"""
import subprocess, os, sys
from PIL import Image, ImageDraw, ImageFont
D=sys.argv[1]; OUT=sys.argv[2]; B=sys.argv[3] if len(sys.argv)>3 else './target/debug/disklet'
if not os.path.isfile(os.path.join(D,'.disklet-demo-fixture')):
    print(f'render-demo: {D} was not made by scripts/gen-fixture.py demo; refusing',file=sys.stderr)
    sys.exit(2)
COLS,ROWS=100,30
font=ImageFont.truetype('/System/Library/Fonts/Menlo.ttc',15,index=0)
bold=ImageFont.truetype('/System/Library/Fonts/Menlo.ttc',15,index=1)
cw=int(round(font.getlength('M'))); ch=20; pad=14
BG=(24,24,37); FG=(205,214,244); DIM=(127,132,156); YEL=(249,226,175); CYA=(137,220,235); RED=(243,139,168); GRN=(166,227,161)
def frame_text(keys):
    env=dict(os.environ, DISKLET_ALLOW_SCRIPTED_REMOVAL='1')
    cmd=[B,D,'--home',D,'--large-file-min','5MB','--render-once',f'{COLS}x{ROWS}']
    if keys: cmd+=['--keys',keys]
    return subprocess.run(cmd,capture_output=True,text=True,env=env,check=True).stdout.split('\n')[:ROWS]
def colours(lines):
    col=[[FG]*COLS for _ in range(ROWS)]; bd=[[False]*COLS for _ in range(ROWS)]
    permanent=any('╔' in l for l in lines)
    for y,l in enumerate(lines):
        l=l.ljust(COLS)
        if y in (0,1) or y>=ROWS-3:
            for x in range(COLS): col[y][x]=DIM if y>=ROWS-1 else FG
        for x,c in enumerate(l[:COLS]):
            if c in '│┌┐└┘─┬┴├┤': col[y][x]=DIM
            if c=='▸': col[y][x]=CYA
            if c in '╔═╗║╚╝': col[y][x]=RED
        i=0
        while True:
            i=l.find('[x]',i)
            if i<0: break
            j=i
            while j<COLS and l[j] not in '│║▸': j+=1
            for x in range(i,j): col[y][x]=YEL; bd[y][x]=True
            i=j
        for word,c in (('DRY RUN',YEL),('!!',RED),(' ok ',GRN),('Marked ',YEL),('Delete 1 item permanently',RED),('Delete 3 items permanently',RED),('Type delete to confirm',RED)):
            k=l.find(word)
            if k>=0:
                for x in range(k,min(COLS,k+len(word))): col[y][x]=c; bd[y][x]=True
        k=l.find(' - ')
        if 0<=k and '│' in l[:k+1] and l[k-1]=='│':
            j=k
            while j<COLS and l[j] not in '▸': j+=1
            for x in range(k,min(j,k+36)):
                if l[x]!='│': col[y][x]=DIM
    return col,bd
def render(lines):
    img=Image.new('RGB',(COLS*cw+2*pad,ROWS*ch+2*pad),BG); d=ImageDraw.Draw(img)
    col,bd=colours(lines)
    for y,l in enumerate(lines):
        for x,c in enumerate(l[:COLS]):
            if c!=' ': d.text((pad+x*cw,pad+y*ch),c,font=bold if bd[y][x] else font,fill=col[y][x])
    return img
steps=[('',1800),('down',500),('down',500),('4',1500),('4 space',700),('4 space space',700),('4 space space down space',900),
       ('4 space space down space 7',1600),('4 space space down space x',2200),('4 space space down space x D',1500)]
typed='4 space space down space x D'
for c in 'delete':
    typed+=' '+c; steps.append((typed,220))
steps[-1]=(typed,900)
frames=[];durs=[]
for keys,ms in steps:
    k=keys if keys!='down' else ' '.join(['down']*(1+sum(1 for s,_ in steps[:len(frames)] if s=='down')))
    frames.append(render(frame_text(k))); durs.append(ms)
frames.append(render(frame_text(typed+' enter'))); durs.append(2200)   # removes the marked fixture folders
frames.append(render(frame_text('4'))); durs.append(2500)
pal=frames[0].quantize(colors=32,method=Image.Quantize.MEDIANCUT)
q=[f.quantize(palette=pal,dither=Image.Dither.NONE) for f in frames]
q[0].save(OUT,save_all=True,append_images=q[1:],duration=durs,loop=0,optimize=True)
frames[8].save(OUT.replace('.gif','-review.png')); frames[3].save(OUT.replace('.gif','-overview.png'))
print(len(frames),'frames',os.path.getsize(OUT)//1024,'KiB')
