from kit import *
RED=lambda:paint('tower red',(.27,.050,.028),.46,.1,(.105,.040,.028),.95,1.7,.45,9.)
ROOF=lambda:paint('roof red',(.150,.042,.030),.62,.1,(.070,.046,.036),1.,1.6,.55,2.4)
IRON=lambda:paint('gallery iron',(.42,.40,.34),.45,.5,(.16,.09,.05),.8,5,.2)
DARK=lambda:paint('dark iron',(.03,.028,.026),.5,.5)
S=3.9;ANG=math.radians(-38);CORNER=V((4.5,21,0))
def base():
    # the shaft's own frame: +x runs along the front face, -y is the front face's outside
    ex=V((math.cos(ANG),math.sin(ANG),0));ey=V((-math.sin(ANG),math.cos(ANG),0));c=CORNER-ex*S/2+ey*S/2
    return Matrix.Translation(c)@Matrix.Rotation(ANG,4,'Z')
def corrugated(m,o,u,v,L,H,mat,rib=.105,amp=.017,rows=1):
    n=int(L/rib)*8;nrm=V(u).cross(V(v));o,u,v=V(o),V(u),V(v);vs=[];fs=[]
    for j in range(rows+1):
        for i in range(n+1):x=L*i/n;vs.append(o+u*x+v*(H*j/rows)+nrm*(amp*math.sin(2*math.pi*x/rib)))
    for j in range(rows):
        for i in range(n):k=j*(n+1)+i;fs.append((k,k+1,k+n+2,k+n+1))
    m.add(vs,fs,mat)
def hip_roof(m,sides,off,prof,mat,ridge,rib=.12,amp=.02,rows=16):
    """tin roof with any number of sides; prof gives (distance from the middle, height) from top to eave"""
    from scipy.interpolate import PchipInterpolator as PI
    t=math.tan(math.pi/sides);r0,r1=prof[0][0],prof[-1][0];_h=PI([p[0] for p in prof],[p[1] for p in prof]);_x=np.linspace(r0,r1,200);_y=_h(_x);hz=lambda r:float(np.interp(r,_x,_y))
    for k in range(sides):
        a=off+2*math.pi*k/sides;d=V((math.cos(a),math.sin(a),0));e=V((-d.y,d.x,0));n=int(2*r1*t/rib)*6;vs=[];fs=[];cols=[]
        for i in range(n+1):
            x=-r1*t+2*r1*t*i/n;s=max(abs(x)/t,r0);w=amp*math.sin(2*math.pi*x/rib)*min(1,(r1*t-abs(x))/.05+.2);cols.append(len(vs))
            for j in range(rows+1):r=s+(r1-s)*j/rows;vs.append(d*r+e*x+V((0,0,hz(r)+w)))
        for i in range(n):
            for j in range(rows):p,q=cols[i]+j,cols[i+1]+j;fs.append((p,p+1,q+1,q))
        m.add(vs,fs,mat)
        for rr_ in np.linspace(r0*1.15,r1*.97,5):
            for x_ in np.arange(-rr_*t+.2,rr_*t-.15,.36):m.ball(d*rr_+e*x_+V((0,0,hz(rr_)+amp)),.016,ridge,5)
        b=a+math.pi/sides;g=V((math.cos(b),math.sin(b),0))/math.cos(math.pi/sides)
        rr=np.linspace(r0,r1,rows)
        for j in range(rows-1):
            p=g*rr[j]+V((0,0,hz(rr[j])+.03));q=g*rr[j+1]+V((0,0,hz(rr[j+1])+.03));m.beam(p,q,.17,.05,ridge)
def dial(name,mtx,r,ring,face,mark,inner,hands):
    """a clock face as separate parts; the hands are their own objects, turned by the time"""
    m=Mesh();n=96;C=lambda q:V((math.sin(q),0,math.cos(q)))
    def disc(r0,r1,y,mat):
        vs=[];fs=[]
        for i in range(n):q=2*math.pi*i/n;vs+=[C(q)*r0+V((0,y,0)),C(q)*r1+V((0,y,0))]
        for i in range(n):j=(i+1)%n;fs.append((2*i,2*j,2*j+1,2*i+1))
        m.add(vs,fs,mat)
    def rim(r1,y0,y1,mat):
        vs=[];
        for i in range(n):q=2*math.pi*i/n;vs+=[C(q)*r1+V((0,y0,0)),C(q)*r1+V((0,y1,0))]
        m.add(vs,[(2*i,2*((i+1)%n),2*((i+1)%n)+1,2*i+1) for i in range(n)],mat)
    disc(.63*r,r,-.10,ring);rim(r,0,-.10,ring);disc(0.001,.63*r,-.105,face);disc(.625*r,.655*r,-.115,mark)
    for i in range(60):q=2*math.pi*i/60;p=C(q)*r*.64;m.ball(p+V((0,-.118,0)),.010*r,ring,6)
    disc(.385*r,.395*r,-.112,ring)
    for i in range(12):q=2*math.pi*(i+.5)/12;m.beam(C(q)*r*.39+V((0,-.110,0)),C(q)*r*.63+V((0,-.110,0)),.004,.014*r,ring,up=(math.cos(q),0,-math.sin(q)))
    o=m.obj(name,'Clock',at=mtx)
    font=bpy.data.fonts.load('/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf',check_existing=True)
    for i,t in enumerate(['XII','I','II','III','IIII','V','VI','VII','VIII','IX','X','XI']):
        for rad,size,mat,y in((.825,.30,mark,-.103),(.51,.17,ring,-.108)):
            c=bpy.data.curves.new(f'{name} {t}','FONT');c.body=t;c.font=font;c.size=size*r*1.08;c.align_x='CENTER';c.align_y='CENTER';c.extrude=.006;c.materials.append(mat)
            x=bpy.data.objects.new(c.name,c);coll('Clock').objects.link(x);q=2*math.pi*i/12;sx=.80 if len(t)<4 else .66
            x.matrix_world=mtx@Matrix.Translation(C(q)*r*rad+V((0,y,0)))@Matrix.Rotation(q,4,'Y')@Matrix.Rotation(math.pi/2,4,'X')@Matrix.Diagonal((sx,1,1,1))
    for kind,L,w,y in(('hour',.40,.052,-.135),('minute',.60,.034,-.150)):
        h=Mesh();h.add([(-w*r,0,0),(0,0,L*r),(w*r,0,0),(w*1.5*r,0,-.15*r),(-w*1.5*r,0,-.15*r),(-w*r,-.012,0),(0,-.012,L*r),(w*r,-.012,0),(w*1.5*r,-.012,-.15*r),(-w*1.5*r,-.012,-.15*r)],[(0,1,2,3,4),(9,8,7,6,5),(0,5,6,1),(1,6,7,2),(2,7,8,3),(3,8,9,4),(4,9,5,0)],hands)
        x=h.obj(f'{name} {kind} hand','Clock');x['pivot']=[list(q) for q in (mtx@Matrix.Translation((0,y,0)))]
def set_time(hour):
    for o in coll('Clock').objects:
        if 'pivot' in o:
            f=(hour%12)/12 if 'hour' in o.name else hour%1;o.matrix_world=Matrix([list(r) for r in o['pivot']])@Matrix.Rotation(2*math.pi*f,4,'Y')
def build():
    B=base();h=S/2;Z0,Z1=7.6,16.2
    m=Mesh();red=RED()
    for a in range(4):
        r=Matrix.Rotation(a*math.pi/2,3,'Z');corrugated(m,r@V((-h,-h,Z0)),r@V((1,0,0)),(0,0,1),S,Z1-Z0,red)
        m.beam(r@V((-h,-h,Z0)),r@V((-h,-h,Z1)),.10,.10,red);m.beam(r@V((-h,-h-.02,12.15)),r@V((h,-h-.02,12.15)),.05,.035,red);m.beam(r@V((-h,-h-.02,16.0)),r@V((h,-h-.02,16.0)),.10,.20,red)
    m.obj('Tower shaft','Tower',at=B)
    m=Mesh();hip_roof(m,8,0+math.pi/8,[(1.3,11.2),(1.95,10.15),(2.7,9.2),(3.8,8.15),(5.0,7.35),(6.3,6.75)],ROOF(),ROOF());m.obj('Lower roof','Tower',at=B)
    m=Mesh();hip_roof(m,4,0,[(.10,20.75),(1.0,18.85),(2.0,16.75),(2.35,16.45)],ROOF(),ROOF(),.12,.018,14);m.obj('Spire','Tower',at=B)
    # gallery
    m=Mesh();I=IRON();g=h+.42;zt,zb=17.35,16.38
    m.box((0,0,16.28),(2*g,2*g,.10),DARK())
    for a in range(4):
        r=Matrix.Rotation(a*math.pi/2,3,'Z');P=lambda x,z:r@V((x,-g,z))
        for z in(zt,zt-.13,zb,zb+.10):m.beam(P(-g,z),P(g,z),.035,.035,I)
        N=5;w=2*g/N
        for i in range(N+1):
            x=-g+i*w;m.beam(P(x,zb-.05),P(x,zt+.10),.05,.05,I);m.tube(P(x,zt+.10),P(x,zt+.32),.028,.004,I,6);m.ball(P(x,zt+.13),.045,I,6)
        for i in range(N):
            x0,x1=-g+i*w,-g+(i+1)*w;c=(x0+x1)/2;z0,z1=zb+.10,zt-.13;zc=(z0+z1)/2
            m.beam(P(x0,z0),P(x1,z1),.022,.022,I);m.beam(P(x0,z1),P(x1,z0),.022,.022,I);m.beam(P(c,z0),P(c,z1),.018,.018,I);m.beam(P(x0,zc),P(c,z1),.018,.018,I);m.beam(P(c,z1),P(x1,zc),.018,.018,I);m.beam(P(x0,zc),P(c,z0),.018,.018,I);m.beam(P(c,z0),P(x1,zc),.018,.018,I)
            k=14;[m.beam(P(c+.13*math.cos(q*2*math.pi/k),zc+.13*math.sin(q*2*math.pi/k)),P(c+.13*math.cos((q+1)*2*math.pi/k),zc+.13*math.sin((q+1)*2*math.pi/k)),.022,.022,I) for q in range(k)]
        for x in(-h,h):m.beam(r@V((x*.98,-h,15.75)),r@V((x*1.0,-g+.03,16.24)),.05,.05,DARK())
    m.obj('Gallery','Tower',at=B)
    m=Mesh();D=DARK();z=20.6
    for r0,r1,a,b in((.16,.13,0,.18),(.06,.05,.18,.30),(.05,.03,.42,1.0),(.018,.006,1.0,1.75)):m.tube((0,0,z+a),(0,0,z+b),r0,r1,D,10)
    m.ball((0,0,z+.37),.12,D,12);m.ball((0,0,z+.62),.055,D,10)
    for a in range(4):
        q=a*math.pi/2;[m.beam((.02*math.cos(q),.02*math.sin(q),z+.80),(.14*math.cos(q),.14*math.sin(q),z+.86),.016,.016,D),m.ball((.14*math.cos(q),.14*math.sin(q),z+.89),.026,D,6)]
    m.add([(0,0,z+1.20),(-.16,0,z+1.24),(-.12,0,z+1.31),(-.17,0,z+1.38),(0,0,z+1.36)],[(0,1,2,3,4)],D);m.obj('Weather vane','Tower',at=B)
    # clocks
    blk=paint('dial black',(.013,.012,.012),.30,.0,(.03,.026,.022),.6,2.5,.08);cream=paint('dial cream',(.74,.70,.58),.5);glass=paint('dial glass',(.80,.80,.76),.22,emit=(1,.78,.48),power=0.);hand=paint('hand',(.008,.008,.009),.3)
    F=B@Matrix.Translation((0,-h-.02,14.15));SD=B@Matrix.Rotation(math.pi/2,4,'Z')@Matrix.Translation((0,-h-.02,14.15))
    dial('Front clock',F,1.57,blk,glass,cream,blk,hand);dial('Side clock',SD,1.57,blk,glass,cream,blk,hand)
    for nm,q,x in(('Small front clock',0,1.42),('Small side clock',math.pi/2,-1.42)):dial(nm,B@Matrix.Rotation(q,4,'Z')@Matrix.Translation((x,-h-.02,15.62)),.30,blk,blk,cream,cream,cream)
    # little shuttered windows with canopies
    m=Mesh()
    for a in(0,1):
        r=Matrix.Rotation(a*math.pi/2,3,'Z');m.box(r@V((0,-h-.03,11.55)),r.to_quaternion()@V((.36,.06,.55)) if a==0 else (.06,.36,.55),D);m.beam(r@V((-.55,-h-.35,11.22)),r@V((.25,-h-.35,11.22)),.30,.05,IRON())
    m.obj('Shaft windows','Tower',at=B)
