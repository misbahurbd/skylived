#!/usr/bin/env python3
"""Turns one landscape picture into a Skylived wallpaper.

    make_wallpaper.py picture.png --id tea-hills --name "Tea Hills" [--credit "..."] [--out dir]
                      [--dehaze 0.6] [--gain 1.0] [--open x0,x1,y0,y1] [--view report.jpg]

Best pictures: 3360x1920 or larger, soft even light, clear air, open sky, no people or buildings.
It finds the sky, water, plants and distances by itself, removes the picture's own haze and
writes one .sky file. Needs: numpy scipy opencv-contrib-python onnxruntime torch transformers pymatting
and the two models named below."""
import argparse,json,os,subprocess,sys,numpy as np,cv2
W,H=map(int,os.environ.get('SKY_SIZE','3360,1920').split(','))
DEPTH=os.environ.get('SKY_DEPTH','models/depth-anything-v2-small.onnx')  # onnx-community/depth-anything-v2-small
SEG=os.environ.get('SKY_SEG','models/mask2former-swin-tiny-ade-semantic')                   # facebook/mask2former-swin-tiny-ade-semantic
PACKER=os.environ.get('SKY_PACKER',os.path.join(os.path.dirname(os.path.abspath(__file__)),'../packer/target/release/packer'))
lin=lambda x:np.where(x<=.04045,x/12.92,((x+.055)/1.055)**2.4).astype('f4')
srgb=lambda x:np.where(x<=.0031308,x*12.92,1.055*np.clip(x,0,None)**(1/2.4)-.055)
g=lambda x,s:cv2.GaussianBlur(np.asarray(x,'f4'),(0,0),s)
ss=lambda a,b,x:(lambda t:t*t*(3-2*t))(np.clip((x-a)/(b-a),0,1)).astype('f4')
lum=lambda x:x@np.array([.25,.6,.15],'f4')
big=lambda x:cv2.resize(np.asarray(x,'f4'),(W,H),interpolation=cv2.INTER_LINEAR)
E8=lambda x:(np.clip(x,0,1)*255+.5).astype('u1')
def depth(im):
    import onnxruntime as ort
    s=ort.InferenceSession(DEPTH);i=cv2.resize(im,(1372,784),interpolation=cv2.INTER_AREA);i=((i-[.485,.456,.406])/[.229,.224,.225]).transpose(2,0,1)[None].astype('f4')
    d=s.run(None,{s.get_inputs()[0].name:i})[0].squeeze();return d/d.max()
def classes(im):
    """soft masks for the things weather treats differently"""
    import torch
    from transformers import Mask2FormerForUniversalSegmentation as M
    m=M.from_pretrained(SEG).eval();names={int(k):v.lower() for k,v in m.config.id2label.items()}
    i=cv2.resize(im,(1344,768),interpolation=cv2.INTER_AREA);i=((i-[.485,.456,.406])/[.229,.224,.225]).transpose(2,0,1)[None].astype('f4')
    with torch.inference_mode():o=m(pixel_values=torch.from_numpy(i))
    p=torch.einsum('bqc,bqhw->bchw',o.class_queries_logits.softmax(-1)[...,:-1],o.masks_queries_logits.sigmoid())[0].numpy();p/=p.sum(0)+1e-6
    G={'sky':['sky'],'water':['water','sea','river','lake','swimming pool'],'plant':['tree','grass','plant','palm','flower','field'],'ground':['grass','field','earth','sand','land','path','road','dirt track','hill'],'rock':['rock','mountain','stone']}
    return {k:big(sum(p[i] for i,n in names.items() if any(w in [x.strip() for x in n.replace(';',',').split(',')] for w in v))) for k,v in G.items()}
def sky_cut(im,d,c):
    """how much sky shows through each pixel, and what the thing in front looks like without it"""
    from pymatting import estimate_alpha_cf,estimate_foreground_ml
    gi=im.mean(2);K=lambda n:cv2.getStructuringElement(cv2.MORPH_ELLIPSE,(n,n))
    s=((c['sky']>.5)&(d<.03)).astype('u1');n,l=cv2.connectedComponents(s);keep=np.unique(l[:4]);s=(np.isin(l,keep[keep>0])).astype('u1')
    s=cv2.morphologyEx(s,cv2.MORPH_CLOSE,K(9));rows=np.where(s.any(1))[0];T=min(H,(rows.max() if len(rows) else 0)+70);out=np.zeros((H,W),'f4')
    if T<80:return out,im
    sure=cv2.erode(s,K(23),borderType=cv2.BORDER_REPLICATE);notsky=1-cv2.dilate(s,K(41));tri=np.full((T,W),.5);tri[sure[:T]>0]=1;tri[notsky[:T]>0]=0
    # near the edge, what differs clearly from the local sky is not sky
    w=sure.astype('f4');loc=np.dstack([g(im[...,k]*w,45) for k in range(3)])/(g(w,45)[...,None]+1e-4);diff=np.abs(im-loc).max(2)*(g(w,45)>1e-3);tri[(diff[:T]>.30)&(tri==.5)]=0
    # gaps inside a tree's crown: the colour of the sky, with a near tree around them
    wide=g(w,130);far=np.dstack([g(im[...,k]*w,130) for k in range(3)])/(wide[...,None]+1e-4);near=(d>.10)&(c['plant']>.35)&(wide>2e-3);m=np.abs(im-far).max(2);lf=lum(far)
    tri[(near&(m<.22)&(lum(im)>.62*lf))[:T]]=.5;tri[(near&(m<.07)&(lum(im)>.85*lf))[:T]]=1
    # the skyline behind near trees, joined up from both sides
    hill=np.where((s>0)&(d<.03),1,0);col=np.array([np.where(hill[:,x])[0].max()/H if hill[:,x].any() else np.nan for x in range(0,W,8)]);nearcol=(cv2.dilate(((d>.12)&(c['plant']>.3)).astype('u1'),K(25))[:int(rows.max())+1].mean(0)>.03)[::8] if len(rows) else np.zeros(W//8,bool)
    nearcol=np.convolve(nearcol,np.ones(9),'same')>0;col[nearcol]=np.nan;ok=~np.isnan(col);xs=np.arange(len(col));col=np.interp(xs,xs[ok],col[ok]) if ok.any() else np.full(len(col),.3);col=cv2.morphologyEx(cv2.copyMakeBorder(col[None].astype('f4'),0,0,95,95,cv2.BORDER_REPLICATE),cv2.MORPH_CLOSE,np.ones((1,95)))[0,95:-95]
    ridge=cv2.resize(cv2.blur(col[None].astype('f4'),(5,1)),(W,1))[0]-.004;yy_top=np.mgrid[0:H,0:W][0]/H
    q=2;small=cv2.resize(im[:T],(W//q,T//q),interpolation=cv2.INTER_AREA).astype('f8');ts=cv2.resize(tri,(W//q,T//q),interpolation=cv2.INTER_NEAREST)
    a=estimate_alpha_cf(small,ts,laplacian_kwargs={'epsilon':1e-6},cg_kwargs={'maxiter':600,'rtol':1e-6});a=np.clip(cv2.resize(a,(W,T)),0,1)
    a=np.clip(cv2.ximgproc.guidedFilter(im[:T].astype('f4'),a.astype('f4'),4,1e-4),0,1);a=ss(.08,.92,a);a[tri==1]=1;a[tri==0]=0
    # second opinion from colour alone: is this pixel nearer to the sky or to what stands before it, right here?
    I=im[:T].astype('f4');nr=cv2.dilate(((d>.10)&(c['plant']>.25)).astype('u1'),K(31))[:T].astype('f4');nr=g(nr,4);S=(sure[:T]>0).astype('f4');ws=g(S,18)
    B=np.dstack([g(I[...,k]*S,18) for k in range(3)])/(ws[...,None]+1e-4);G0=(notsky[:T]>0).astype('f4');wg=g(G0,18);Fg=np.dstack([g(I[...,k]*G0,18) for k in range(3)])/(wg[...,None]+1e-4)
    D=B-Fg;n2=(D*D).sum(2);ln=((I-Fg)*D).sum(2)/(n2+1e-4);sureish=ss(.03,.10,np.sqrt(n2))*ss(.004,.03,np.minimum(ws,wg))*(tri==.5);a=a*(1-sureish)+ss(.32,.68,ln)*sureish
    out[:T]=a
    # a smooth sky can be described exactly, and then every leaf and twig is simply what is darker than it
    X=lambda y,x:np.stack([np.ones_like(x),x,y,x*x,x*y,y*y,x**3,y**3,x*x*y],-1);yy,xx=np.mgrid[0:T:8,0:W:8].astype('f4');yy/=H;xx/=W;m=sure[:T:8,::8]>0
    if m.sum()>200:
        A=X(yy[m],xx[m]);P=im[:T:8,::8][m];w8=np.ones(len(P))
        for _ in range(6):co=np.linalg.lstsq(A*w8[:,None],P*w8[:,None],rcond=None)[0];rs=np.abs(A@co-P).max(1);w8=1/(1+(rs/.02)**2)
        good=np.median(rs);print('sky smoothness',round(float(good),4))
        if good<.03:
            M=cv2.resize((X(yy,xx)@co).astype('f4'),(W,T));lo,hi=np.percentile(P,2,0),np.percentile(P,98,0);M=np.clip(M,lo-.06,hi+.06);lm=lum(M);li=lum(I);far_edge=(~(nr>.3));q=li/lm
            # how dark the hills are where they meet the sky decides where to split
            e=((cv2.dilate(s,K(61))-cv2.dilate(s,K(25)))[:T]>0)&(nr<.05)&(d[:T]<.12);hill_q=float(np.percentile(q[e],70)) if e.sum()>500 else .7;hi_=.985;lo_=min(max(hill_q+.02,.70),.93);print('split',round(lo_,3))
            hue=np.abs(I/(li[...,None]+.02)-M/(lm[...,None]+.02)).max(2);lw_=np.where(nr>.05,lo_,max(lo_,.985-9*max(good,.010)));key=ss(lw_,lw_+(hi_-lw_)*.75,q)*(1-ss(.10,.22,hue))
            yT=np.mgrid[0:T,0:W][0]/H;zone=1-ss(ridge+.004,ridge+.022,yT);zone=np.maximum(zone,(tri==.5)*(1-ss(ridge+.03,ridge+.05,yT)));out[:T]=key*zone;out[:T][sure[:T]>0]=1
            n,l,st,_=cv2.connectedComponentsWithStats((out[:T]<.5).astype('u1'));small_=np.where((st[:,4]<260))[0];out[:T][np.isin(l,small_)&(out[:T]<.9)&(nr<.05)]=1 # specks floating in the sky
            C=(I-out[:T,:,None]*M)/np.maximum(1-out[:T,:,None],.08);F=im.copy();F[:T]=np.clip(np.where(out[:T,:,None]>.03,C,I),0,1);return out,F
    F=im.copy();F[:T]=estimate_foreground_ml(im[:T].astype('f8'),1-out[:T].astype('f8'));return out,F
def fill(c,w):
    r=np.zeros_like(c);rw=np.zeros_like(w)
    for s in(2,5,12,30,80,200):
        k=g(w,s);cc=np.dstack([g(c[...,i]*w,s) for i in range(3)])/(k[...,None]+1e-6);q=np.clip(k*8,0,1)*(1-rw);r+=cc*q[...,None];rw+=q
    return c*w[...,None]+r/(rw[...,None]+1e-6)*(1-w[...,None])
def open_sky(sky):
    """the widest clear window for Sun, Moon and lightning, in scene units"""
    A=W/H;bottom=np.array([(np.argmax(sky[:,x]<.5) if sky[0,x]>.5 else 0)/H for x in range(0,W,8)]);bottom=cv2.blur(bottom[None].astype('f4'),(9,1))[0];n=len(bottom);best=(0,)
    for w in range(int(n*.16),int(n*.62),6):
        for x in range(int(n*.06),int(n*.94)-w,6):
            hgt=np.percentile(bottom[x:x+w],12);sc=hgt*(w/n)**.45*(1-.25*abs((x+w/2)/n-.5))
            if hgt>.10 and sc>best[0]:best=(sc,x,w,hgt)
    if len(best)==1:return [-.2,.2,.80,.93]
    _,x,w,hgt=best;return [round(float((v/n-.5)*A),3) for v in(x+w*.06,x+w*.94)]+[round(float(max(1-hgt+.045,.55)),3),.935]
def main():
    p=argparse.ArgumentParser();p.add_argument('picture');p.add_argument('--id',required=True);p.add_argument('--name',required=True);p.add_argument('--credit',default='');p.add_argument('--out',default='.');p.add_argument('--dehaze',type=float,default=.5);p.add_argument('--gain',type=float,default=1.0);p.add_argument('--open',default='');p.add_argument('--view',default='');p.add_argument('--horizon',type=float,default=0);p.add_argument('--base',type=float,default=.5);p.add_argument('--relief',default='',help='your own distance map, near is white');p.add_argument('--sky',default='',help='your own sky mask, white is sky');p.add_argument('--water',default='',help='your own water mask');p.add_argument('--lights',default='',help='picture of what glows at night');p.add_argument('--dials',default='',help='clock faces as JSON: [[x,y,half width,half height,lean,hand colour],...]');a=p.parse_args()
    im=cv2.imread(a.picture)[...,::-1];h,w=im.shape[:2];A=W/H
    if w/h>A:n=int(h*A);im=im[:,(w-n)//2:(w-n)//2+n]
    else:n=int(w/A);im=im[(h-n)//2:(h-n)//2+n]
    im=cv2.resize(im,(W,H),interpolation=cv2.INTER_AREA if w>W else cv2.INTER_CUBIC).astype('f4')/255
    d0=cv2.imread(a.relief,0).astype('f4')/255 if a.relief else depth(im);d=big(d0);c=classes(im);gi=im.mean(2);yy,xx=np.mgrid[0:H,0:W].astype('f4');yy/=H;xx/=W
    df=np.clip(cv2.ximgproc.guidedFilter(gi.astype('f4'),d,8,3e-4),0,1)
    mask=lambda f:cv2.resize(cv2.imread(f,0),(W,H),interpolation=cv2.INTER_AREA).astype('f4')/255
    if a.sky:
        sky=mask(a.sky);bg=fill(im,ss(.9,1,sky));F=np.where((sky[...,None]>.03)&(sky[...,None]<.97),np.clip((im-sky[...,None]*bg)/np.maximum(1-sky[...,None],.1),0,1),im)
    else:sky,F=sky_cut(im,d,c)
    L=lin(np.clip(np.where(sky[...,None]>.002,F,im),0,1))
    # --- water
    wat=(c['water']>.5).astype('u1');n,l,st,_=cv2.connectedComponentsWithStats(wat);
    for i in range(1,n):
        if st[i,4]<W*H*.004:wat[l==i]=0
    has=wat.mean()>.01
    if a.water:has=True;water=mask(a.water);wat=(water>.5).astype('u1')
    if has:
        if not a.water:water=np.clip(cv2.ximgproc.guidedFilter(im.astype('f4'),wat.astype('f4'),14,8e-4),0,1);water=ss(.30,.70,water) if not a.water else water
        # leaves floating on it don't ripple or mirror
        o=np.clip(im,.02,1);pad=ss(1.35,1.75,np.minimum(o[...,0]*1.12,o[...,1])/o[...,2])*ss(.20,.32,o[...,1])*(o[...,1]>o[...,0]*.92);pad=g(cv2.morphologyEx(pad.astype('f4'),cv2.MORPH_OPEN,np.ones((5,5))),1.2);open_water=water.copy();water=water*(1-pad)
        rows=np.where((open_water>.5).mean(1)>.03)[0];wl=1-rows.min()/H
    else:water=np.zeros((H,W),'f4');wl=0
    # --- the picture's own haze, by distance
    air=np.array([.60,.66,.70],'f4');far=(1-ss(.10,.30,d))*(1-sky)*(1-water);fm=((far>.3)).astype('f4');mn=cv2.erode(np.where(fm>0,L.min(2),1).astype('f4'),np.ones((25,25)));ok=((mn<.99)&(fm>0)).astype('f4');V=g(np.where(ok>0,mn,0),40)/(g(ok,40)+1e-3)*(g(ok,40)>.01)
    t=1-(1-np.clip(1-a.dehaze*V/.60,.25,1))*far;J=np.clip((L-air*(1-t[...,None]))/t[...,None],0,1)
    pl=np.clip(c['plant']+.5*c['ground'],0,1)*(1-sky);hz=((1-t)*1.2).clip(0,.8)*pl;J=J*(1-hz[...,None])+hz[...,None]*lum(J)[...,None]*np.array([.84,1.12,.50],'f4')
    # --- even out strong sun patches so our own Sun can light the scene
    lj=lum(J);land=((1-water)*(1-sky)).astype('f4');loc=g(lj*land,90)/(g(land,90)+1e-3);ref=float(np.median(loc[land>.5])) if (land>.5).any() else .1;aim=np.clip(ref,.07,.13);k=np.clip((aim/(loc+.01))**.45,.5,1.8);J=J*(1+(k-1)*land)[...,None]*a.gain
    alb=fill(np.clip(J,0,1),(1-ss(.02,.3,sky)).astype('f4'))
    if (sky>.5).any():
        near=ss(.12,.3,d);band=np.maximum(cv2.dilate(sky,np.ones((9,9))),cv2.dilate(sky,np.ones((41,41)))*(1-near));inner=fill(np.clip(J,0,1),(1-ss(.02,.3,band)).astype('f4'));k=np.clip(1.12*lum(inner)/(lum(alb)+1e-3),0,1);k=1-(1-k)*ss(.0,.25,band);tint=(near*ss(.0,.3,band)*.85)[...,None];alb=alb*(1-tint)+inner*(lum(alb)/(lum(inner)+1e-3))[...,None].clip(0,1.3)*tint;alb=alb*k[...,None];mix=((1-k)*1.4).clip(0,.8)[...,None];alb=alb*(1-mix)+inner*mix*(lum(alb)/(lum(inner)+1e-3))[...,None].clip(0,1.1)
    lw=lum(alb);sat=(L.max(2)-L.min(2))/(L.max(2)+.01);mir=np.zeros((H,W),'f4')
    if has:
        far_w=ss(.0,.16,(1-yy)-0)*ss(.12,.0,wl-(1-yy)) # near the far shore water is mostly mirror
        mir=ss(.05,.34,g(lum(L),1.5))*(1-ss(.18,.5,g(sat,3)));mir=np.maximum(mir,.62*far_w);mir=np.maximum(mir,.16)*water;alb=alb*(1-water[...,None])+alb*(.92-.72*mir)[...,None]*water[...,None]
    # --- leaves move, tops collect snow, slopes face the light
    fol=g(np.clip(c['plant'],0,1)*(1-water)*(1-sky),3)*(.30+.70*ss(.03,.09,d))*ss(.006,.03,g(lum(alb),3))
    la=np.sqrt(lum(alb)+1e-4);sx=lambda x:cv2.Sobel(np.asarray(x,'f4'),cv2.CV_32F,1,0);sy=lambda x:cv2.Sobel(np.asarray(x,'f4'),cv2.CV_32F,0,1);nrm=lambda x,q:x/(np.percentile(np.abs(x),q)+1e-6)
    nx=np.clip(nrm(-sx(g(la,2.5))-7*sx(g(la,12)),96)*.6+np.clip(nrm(-sx(g(np.log(df+.03),10)),97),-1,1)*.35,-1,1)*(1-water)*(1-sky)
    h2=g(la,1.2)-g(la,7);h2/=g(np.abs(h2),34)+.004;h3=g(la,3)-g(la,16);h3/=g(np.abs(h3),50)+.004;du=np.clip(g(nrm(sy(g(np.log(df+.03),6)),97),3),-1,1)
    flat=g(np.clip(c['ground'],0,1)*(1-water)*(1-sky),10);sn=.20+.045*h2+.07*h3+.17*du+.10*fol+.34*flat*(.8+.2*h3)+.10*c['rock'];sn=np.clip(sn,0,1)*(1-water)
    r=np.sqrt(np.where(sky>.5,cv2.erode(df,np.ones((3,3))),df));bot=np.where((sky>.5).any(1))[0];hor=1-(bot.max()/H if len(bot) else .4)
    facts=dict(horizon=a.horizon or round(float(np.clip(hor,.30,.72)),3),waterline=round(float(wl if has else max(hor-.22,.12)),4),aspect=round(A,5),base=a.base,open=[float(v) for v in a.open.split(',')] if a.open else open_sky(sky))
    tmp=os.path.join(a.out,'.'+a.id);os.makedirs(tmp,exist_ok=True);f=lambda n:os.path.join(tmp,n)
    cv2.imwrite(f('alb.png'),E8(srgb(alb))[...,::-1]);cv2.imwrite(f('map.png'),np.dstack([E8(water),E8(sky),E8(r),E8(np.where(water>.5,mir,0))]));cv2.imwrite(f('rel.png'),cv2.resize(np.dstack([E8(fol),E8(sn),E8(nx*.5+.5),E8(1-(mask(a.lights) if a.lights else 0*nx))]),(W//2,H//2),interpolation=cv2.INTER_AREA))
    cv2.imwrite(f('thumb.jpg'),cv2.resize(E8(im)[...,::-1],(256,160),interpolation=cv2.INTER_AREA),[1,86]);json.dump(dict(id=a.id,name=a.name,credit=a.credit,**facts,**({'dials':json.loads(a.dials)} if a.dials else {})),open(f('card.json'),'w'))
    out=os.path.join(a.out,a.id+'.sky');subprocess.run([PACKER,out,f('card.json'),f('alb.png')+':srgb',f('map.png')+':map',f('rel.png')+(':map' if a.lights else ':data'),f('thumb.jpg')+':thumb'],check=True);print(json.dumps(facts))
    if a.view:
        q=lambda x:cv2.resize(x,(896,512),interpolation=cv2.INTER_AREA);cv2.imwrite(a.view,np.vstack([np.hstack([q(E8(srgb(np.clip(alb*1.5,0,1)))[...,::-1]),q(np.dstack([E8(water),E8(sky),E8(mir)]))]),np.hstack([q(np.dstack([E8(fol),E8(sn),E8(nx*.5+.5)])),q(cv2.applyColorMap(E8(r),cv2.COLORMAP_TURBO))])]))
if __name__=='__main__':main()
