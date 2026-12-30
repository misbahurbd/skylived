from kit import *
P1=V((-4.95,37,0));D=V((.768,.641,0)).normalized();N=V((D.y,-D.x,0));ZD=7.55;W=5.6
at=lambda t,s,z:P1+D*t+N*s+V((0,0,z))
STEEL=lambda:paint('bridge red',(.205,.074,.034),.60,.25,(.085,.044,.028),1.,2.6,.55,1.8)
def truss(m,t0,t1,H,n,side,st,end):
    """a riveted truss: end posts, chords, verticals and crossing diagonals"""
    zb,zt=ZD+.05,ZD+H;step=(t1-t0)/n;b=lambda i,z:at(t0+i*step,side,z);w=.30 if H>4 else .22
    L_=t1-t0
    for u in np.arange(.3,L_,.45):
        for v in(-.12,.12):m.ball(b(0,zb)+D*u+N*(w/2+.005)+V((0,0,v)),.018,st,5)
    m.beam(b(0,zb),b(n,zb),w,w*1.3,st);m.beam(b(1,zt),b(n-1,zt),w,w*1.1,st);m.beam(b(0,zb),b(1,zt),w,w,st);m.beam(b(n,zb),b(n-1,zt),w,w,st)
    for i in range(1,n):
        m.beam(b(i,zb),b(i,zt),w*.55,w*.7,st)
        if i<n-1:
            m.beam(b(i,zb),b(i+1,zt),w*.42,w*.5,st);
            if H>4:m.beam(b(i,zt),b(i+1,zb),w*.42,w*.5,st)
        for z in(zb,zt):
            big=H>4;q=.62 if big else .36;y=w/2+.03
            for sg in(-1,1):m.box(b(i,z)+N*sg*y,(q,.03,q),st,Matrix((D,N,V((0,0,1)))).transposed())
            for u in np.linspace(-q*.4,q*.4,4 if big else 3):
                for v in np.linspace(-q*.4,q*.4,4 if big else 3):m.ball(b(i,z)+N*(y+.02)+D*u+V((0,0,v)),.022,st,5)
def pier(m,t,st,z0=-1.):
    top=ZD-1.15
    for a in(-1.9,1.9):
        for s in(-W/2+.3,0,W/2-.3):m.beam(at(t+a,s,z0),at(t+a,s,top),.30,.30,st)
    zs=np.linspace(-.2,top,4)
    for z in zs:
        for a in(-1.9,1.9):m.beam(at(t+a,-W/2+.3,z),at(t+a,W/2-.3,z),.18,.20,st)
        for s in(-W/2+.3,W/2-.3):m.beam(at(t-1.9,s,z),at(t+1.9,s,z),.18,.20,st)
    for z,y in zip(zs,zs[1:]):
        for s in(-W/2+.3,W/2-.3):m.beam(at(t-1.9,s,z),at(t+1.9,s,y),.11,.13,st);m.beam(at(t-1.9,s,y),at(t+1.9,s,z),.11,.13,st)
        for a in(-1.9,1.9):
            for s0,s1 in((-W/2+.3,0),(0,W/2-.3)):m.beam(at(t+a,s0,z),at(t+a,s1,y),.11,.13,st);m.beam(at(t+a,s0,y),at(t+a,s1,z),.11,.13,st)
    m.box(at(t,0,top+.28),(4.9,W+.5,.55),st,Matrix((D,N,V((0,0,1)))).transposed())
def build():
    st=STEEL();road=paint('deck road',(.105,.10,.095),.85,0,(.055,.05,.045),.7,1.1,.4);T0,T1=-40,96
    m=Mesh();rot=Matrix((D,N,V((0,0,1)))).transposed();m.box(at((T0+T1)/2,0,ZD-.12),(T1-T0,W-.2,.16),road,rot);m.obj('Deck road','Bridge')
    m=Mesh()
    for s in(-W/2,W/2):m.beam(at(T0,s,ZD-.30),at(T1,s,ZD-.30),.18,.62,st)
    for t in np.arange(T0,T1,2.5):m.beam(at(t,-W/2,ZD-.38),at(t,W/2,ZD-.38),.16,.36,st)
    m.obj('Deck girders','Bridge')
    for nm,a,b,H,n in(('Near approach truss',-17.2,-.6,1.75,7),('Main truss west',1.2,42.6,5.85,9),('Far approach truss',44,59,1.9,6)):
        for side,sn in((W/2,'near'),(-W/2,'far')):m=Mesh();truss(m,a,b,H,n,side,st,0);m.obj(f'{nm} {sn} side','Bridge')
    m=Mesh();step=(42.6-1.2)/9
    for i in range(1,9):
        t=1.2+i*step;m.beam(at(t,-W/2,ZD+5.85),at(t,W/2,ZD+5.85),.20,.24,st)
        if i<8:m.beam(at(t,-W/2,ZD+5.85),at(t+step,W/2,ZD+5.85),.10,.12,st);m.beam(at(t,W/2,ZD+5.85),at(t+step,-W/2,ZD+5.85),.10,.12,st)
    for t0,t1 in((1.2,1.2+step),(42.6,42.6-step)):
        p=.72;m.beam(at(t0+(t1-t0)*p,-W/2,ZD+5.85*p),at(t0+(t1-t0)*p,W/2,ZD+5.85*p),.14,.16,st)
    m.obj('Top bracing','Bridge')
    m=Mesh()
    for s in(-W/2+.16,W/2-.16):
        for z in(.38,.72,1.05):m.tube(at(T0,s,ZD+z),at(T1,s,ZD+z),.026,.026,st,6)
        for t in np.arange(T0,T1,1.5):m.beam(at(t,s,ZD-.05),at(t,s,ZD+1.10),.055,.055,st)
    m.obj('Railings','Bridge')
    for i,t in enumerate((-18.5,0,21.5,43.3,60,72,84)):m=Mesh();pier(m,t,st);m.obj(f'Pier {i+1}','Bridge')
