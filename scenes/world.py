from kit import *
import bridge as BR
F=1868.;EYE=16.
def ground(px,py,z=0.):
    """where a point of the reference picture lies on a level at height z"""
    y=(EYE-z)*F/(py-650);return V(((px-1190)*y/F,y,z))
def river():
    m=bpy.data.materials.new('river');m.use_nodes=True;n=m.node_tree.nodes;l=m.node_tree.links;b=n['Principled BSDF']
    b.inputs['Base Color'].default_value=(.080,.098,.064,1);b.inputs['Roughness'].default_value=.09;b.inputs['IOR'].default_value=1.33
    tc=n.new('ShaderNodeTexCoord');h=None
    for sc,am,st in((.35,.55,(1,.55,1)),(1.5,.30,(1,.6,1)),(6.,.10,(1,.7,1))):
        mp=n.new('ShaderNodeMapping');mp.inputs['Scale'].default_value=st;mp.inputs['Rotation'].default_value=(0,0,.5);l.new(tc.outputs['Object'],mp.inputs[0]);t=n.new('ShaderNodeTexNoise');t.inputs['Scale'].default_value=sc;t.inputs['Detail'].default_value=4;l.new(mp.outputs[0],t.inputs['Vector'])
        k=n.new('ShaderNodeMath');k.operation='MULTIPLY';k.inputs[1].default_value=am;l.new(t.outputs[0],k.inputs[0])
        if h:a=n.new('ShaderNodeMath');l.new(h,a.inputs[0]);l.new(k.outputs[0],a.inputs[1]);h=a.outputs[0]
        else:h=k.outputs[0]
    bp=n.new('ShaderNodeBump');bp.inputs['Strength'].default_value=.50;bp.inputs['Distance'].default_value=.30;l.new(h,bp.inputs['Height']);l.new(bp.outputs[0],b.inputs['Normal'])
    q=Mesh();q.add([(-900,-20,0),(900,-20,0),(900,1500,0),(-900,1500,0)],[(0,1,2,3)],m);q.obj('Surma river','Water')
SHORE=[(-900,640),(-190,560),(-150,400),(-92,300),(-74,215),(-52,165),(-28,128),(0,108),(28,97),(48,90),(62,80),(78,62),(110,48),(300,30)]
def shore_y(x):return float(np.interp(x,[p[0] for p in SHORE],[p[1] for p in SHORE]))
def land():
    g=paint('grass bank',(.060,.115,.022),.95,0,(.15,.115,.065),.8,.25,.5);rng=np.random.default_rng(3)
    # far bank: rises from the water, then level under the town
    xs=np.concatenate([np.arange(-420,-100,8),np.arange(-100,130,2.5),np.arange(130,420,10)]);ds=[-6,0,1.5,4,8,14,24,60,200,1400];zs=[-2.2,-.12,.5,1.3,2.3,3.3,4.1,4.4,5,14];vs=[];fs=[]
    for d,z in zip(ds,zs):
        for x in xs:w=rng.normal(0,.22) if -1<d<30 else 0;vs.append((x,shore_y(x)+d+2.2*math.sin(x*.21)*(d<30)+w*2,z+w))
    n=len(xs)
    for j in range(len(ds)-1):
        for i in range(n-1):k=j*n+i;fs.append((k,k+1,k+n+1,k+n))
    m=Mesh();m.add(vs,fs,g);m.obj('Far bank','Ground',True)
    # near bank, under the tower
    vs=[];fs=[];xs=np.arange(-26,46,1.2);prof=[(-40,4.2),(0,4.2),(2.0,3.9),(4.5,2.2),(7,.6),(9,-.4),(12,-2)]
    for d,z in prof:
        for x in xs:e=26+.18*max(x,0)-.35*max(-x-3,0);w=rng.normal(0,.12);vs.append((x,e+d+w if d>-9 else -8,z+w*(d>0)))
    n=len(xs)
    for j in range(len(prof)-1):
        for i in range(n-1):k=j*n+i;fs.append((k,k+1,k+n+1,k+n))
    m=Mesh();m.add(vs,fs,g);m.obj('Near bank','Ground',True)
def fence():
    r=paint('fence red',(.30,.045,.03),.6,0,(.12,.05,.03),.7,6);w=paint('fence white',(.72,.70,.64),.7,0,(.35,.32,.27),.8,4);m=Mesh();x=-22.
    k=0
    while x<34:
        y=26.3+.18*max(x,0)-.35*max(-x-3,0);z=4.15
        if k%9==0:m.box((x,y,z+.62),(.20,.20,1.35),w)
        else:m.box((x,y,z+.55),(.085,.03,1.05),r)
        x+=.17;k+=1
    for a,b in((-22,-3),(-3,0),(0,34)):
        f=lambda x:(x,26.33+.18*max(x,0)-.35*max(-x-3,0));[m.beam((*f(a),4.15+z),(*f(b),4.15+z),.04,.07,r) for z in(.30,.86)]
    m.obj('Garden fence','Ground')
def leaf_tree(name,seed,h,spread,col,n=5200):
    rg=np.random.default_rng(seed);bark=paint('bark',(.10,.075,.05),.9,0,(.05,.04,.03),.6,3);m=Mesh();lobes=[]
    if h>3:m.tube((0,0,-1),(0,0,h*.45),.035*h,.02*h,bark,8)
    for i in range(11):
        a=rg.uniform(0,6.28);r=spread*rg.uniform(.15,.75);c=V((r*math.cos(a),r*math.sin(a),h*rg.uniform(.42,.84) if h>3 else h*rg.uniform(.0,.55)));lobes.append((c,spread*rg.uniform(.34,.56)));h>3 and m.tube((0,0,h*rg.uniform(.25,.42)),c,.012*h,.004*h,bark,5)
    lm=paint(name+' leaves',col,.55,0,(col[0]*.55,col[1]*.6,col[2]*.6),.8,1.5,vary=.22,thin=.35)
    for _ in range(n):
        c,r=lobes[rg.integers(len(lobes))];d=rg.normal(size=3);d/=np.linalg.norm(d);p=np.array(c)+d*r*rg.uniform(.72,1.05)*np.array([1,1,.72]);s=rg.uniform(.16,.34)*(h/9 if h>3 else .62)
        u=np.cross(d,rg.normal(size=3));u/=np.linalg.norm(u);v=np.cross(d+rg.normal(size=3)*.6,u);v/=np.linalg.norm(v)
        m.add([p-u*s*.5,p+v*s*.32,p+u*s*.6,p-v*s*.32],[(0,1,2,3)],lm)
    return m.obj(name,'Library')
def palm(name,seed,h):
    rg=np.random.default_rng(seed);bark=paint('palm bark',(.17,.14,.10),.9,0,(.08,.06,.045),.7,4);g=paint('palm leaves',(.055,.13,.025),.5,0,(.10,.12,.03),.6,2,vary=.2,thin=.3);m=Mesh();p=V((0,0,-1));bend=rg.uniform(-.06,.06,2)
    for i in range(8):q=p+V((bend[0]*(i+1)*.5,bend[1]*(i+1)*.5,(h+1)/8));m.tube(p,q,.17-.008*i,.165-.008*i,bark,8,False);p=q
    for i in range(20):
        a=i*2.4;up=rg.uniform(-.25,.95);L=rg.uniform(2.3,3.2);d=V((math.cos(a),math.sin(a),0));e=V((-d.y,d.x,0));pts=[p+d*(L*t)+V((0,0,up*L*t*.8-1.15*L*t*t*.72)) for t in np.linspace(0,1,14)]
        for j in range(13):
            m.beam(pts[j],pts[j+1],.03,.03,g);w=.85*math.sin(math.pi*min(1,(j+1.5)/14))**.6
            for s in(-1,1):t=pts[j];o=e*s*w+(pts[j+1]-pts[j]).normalized()*.35+V((0,0,-.42*w));m.add([t,t+(pts[j+1]-pts[j])*.55,t+o],[(0,1,2)],g)
    return m.obj(name,'Library')
WALLS=[(.44,.34,.21),(.47,.41,.31),(.34,.38,.41),(.42,.39,.35),(.40,.24,.19),(.46,.35,.17),(.30,.36,.32),(.50,.47,.42)]
def building(i,p,ang,w,d,floors,rg,gap_near=False):
    wall=paint(f'wall {i%8}',WALLS[i%8],.85,0,tuple(c*q for c,q in zip(WALLS[i%8],(.30,.29,.27))),.92,.55,.3,7.);trim=paint(f'trim {i%4}',tuple(min(.8,c*1.12) for c in WALLS[(i*3)%8]),.8,0,(.25,.23,.20),.7,.6,streak=4)
    glass=paint('window glass',(.02,.028,.035),.12);lits=[paint(f'window lit {q}',(.05,.045,.035),.3,emit=e,power=0.) for q,e in enumerate(((1,.50,.17),(1,.62,.28),(1,.76,.48),(.72,.86,1)))];lit=lits[min(3,int(rg.choice([0,0,0,1,1,1,1,2,2,3])))];m=Mesh();fh=3.1;H=floors*fh;m.box((0,0,H/2-1.5),(w,d,H+3),wall);n=max(2,int(w/2.7));bal=rg.random()<.6
    for face,(L,off) in enumerate(((w,d),(d,w),(d,w))):
        r=Matrix.Rotation((0,-math.pi/2,math.pi/2)[face],3,'Z');k=max(2,int(L/2.7))
        for f in range(floors):
            z=f*fh;P=lambda x,y,zz:r@V((x,-off/2-y,z+zz));sz=lambda a,b,c:(a,b,c) if face==0 else (b,a,c)
            m.box(P(0,.10,3.0),sz(L+.25,.24,.20),trim)
            for j in range(k):
                x=-L/2+(j+.5)*L/k;door=face==0 and bal and j%3==1
                ww=1.0 if door else 1.35;wh=2.1 if door else 1.35;zc=1.25 if door else 1.65;m.box(P(x,.0,zc),sz(ww+.22,.10,wh+.22),trim);m.box(P(x,.04,zc),sz(ww,.06,wh),lit if rg.random()<.42 else glass);m.box(P(x,.08,zc),sz(.05,.05,wh),trim);m.box(P(x,.16,zc+wh/2+.16),sz(ww+.4,.46,.07),trim)
            if face==0 and bal and f:
                m.box(P(0,.65,-.05),sz(L*.92,1.2,.14),trim)
                for x in np.arange(-L*.45,L*.45,.32):m.box(P(x,1.2,.48),sz(.045,.045,.95),trim)
                m.box(P(0,1.2,.98),sz(L*.92,.08,.08),trim)
    m.box((0,0,H+.45),(w+.1,d+.1,.95),wall);m.box((0,0,H+.95),(w+.35,d+.35,.12),trim);sx=rg.uniform(-w*.25,w*.25);m.box((sx,0,H+2.),(3.2,3.4,3.),wall);m.box((sx,0,H+3.55),(3.7,3.9,.14),trim);tank=paint('water tank',(.03,.03,.035),.5)
    if gap_near:
        # shops at street level: coloured boards and awnings
        for j in range(max(2,int(w/4))):
            x=-w/2+(j+.5)*w/max(2,int(w/4));c=int(rg.integers(6));sg=paint(f'shop board {c}',[(.55,.04,.03),(.03,.16,.42),(.05,.32,.14),(.62,.36,.03),(.60,.58,.52),(.35,.05,.22)][c],.5,emit=[(1,.25,.15),(.25,.55,1),(.3,1,.5),(1,.7,.25),(1,.9,.7),(1,.35,.7)][c],power=0.)
            m.box((x,-d/2-.22,3.1),(w/max(2,int(w/4))*.86,.12,.72),sg);m.add([(x-1.5,-d/2-.15,2.7),(x+1.5,-d/2-.15,2.7),(x+1.5,-d/2-1.5,2.2),(x-1.5,-d/2-1.5,2.2)],[(0,1,2,3)],sg)
    tx=sx+float(rg.choice([-3,3]));m.tube((tx,1,H+.9),(tx,1,H+2.4),.75,.75,tank,14)
    return m.obj(f'Building {i+1}','City',at=frame(p,ang))
def city():
    rg=np.random.default_rng(12);i=0
    for row,(gap,ds) in enumerate(((21,16),(38,17),(60,20),(88,24),(125,24),(180,24))):
        x=-330. if row else -96.
        while x<215:
            w=rg.uniform(11,21);y=shore_y(x)+gap+rg.uniform(-4,5)
            if rg.random()<(.90 if row else .72):building(i,(x,y,4.2),rg.uniform(-.28,.28)+(.35 if x<-30 else -.2),w,rg.uniform(9,14),int(rg.integers(2,4)+(row>0)*rg.integers(0,2)+(row>2)*rg.integers(0,3)+(x>40)*1),rg,row<2);i+=1
            x+=w+rg.uniform(1,6)
    # tin-roofed riverside stalls
    tin=[paint('tin a',(.33,.34,.34),.4,.6,(.20,.09,.05),.8,1.),paint('tin b',(.10,.20,.34),.45,.3,(.2,.1,.06),.6,1.),paint('tin c',(.28,.10,.06),.5,.3,(.12,.06,.04),.7,1.)];wl=paint('stall wall',(.30,.24,.18),.9,0,(.12,.09,.07),.7,1.)
    for k in range(46):
        x=rg.uniform(-52,75);y=shore_y(x)+rg.uniform(12.5,18);w=rg.uniform(3.5,7);m=Mesh();m.box((0,0,1.0),(w,4,3),wl);t=tin[k%3];m.add([(-w/2-.3,-2.5,2.5),(w/2+.3,-2.5,2.5),(w/2+.3,2.4,3.3),(-w/2-.3,2.4,3.3)],[(0,1,2,3)],t);m.obj(f'Stall {k+1}','City',at=frame((x,y,3.4),rg.uniform(-.2,.3)))
def trees():
    lib=[leaf_tree('Rain tree',1,10,5.2,(.045,.115,.018)),leaf_tree('Mango tree',2,8.5,4.2,(.030,.085,.016)),leaf_tree('Neem tree',3,11,4.2,(.060,.135,.028)),leaf_tree('Banyan',4,12,6.6,(.036,.095,.020),7500),palm('Coconut palm',5,10),palm('Betel palm',6,12.5)];rg=np.random.default_rng(8);k=0
    def put(x,d,s,which):
        nonlocal k;k+=1;z=float(np.interp(d,[0,4,8,14,24,60],[-.1,1.3,2.3,3.3,4.1,4.4]));inst(lib[which],f'Tree {k}','Trees',frame((x,shore_y(x)+d,z),rg.uniform(0,6.28),s))
    for _ in range(420):x=rg.uniform(-330,-27);put(x,rg.uniform(3,24),rg.uniform(.7,1.2),int(rg.choice([0,1,2,3,3,4])))
    for _ in range(230):x=rg.uniform(-200,170);put(x,rg.uniform(19,125),rg.uniform(.6,1.15),int(rg.choice([0,1,2,3,4,4,5])))
    for _ in range(22):x=rg.uniform(58,95);put(x,rg.uniform(4,20),rg.uniform(.6,1.0),int(rg.choice([0,1,2,3])))
    # low hedge and shrubs on the near bank
    sh=leaf_tree('Shrub',9,2.2,1.5,(.050,.13,.020),6500)
    for q in range(110):x=rg.uniform(-24,-6) if q<70 else rg.uniform(-3,30);y=(26.9 if q<70 else 25.4)+.18*max(x,0)-.35*max(-x-3,0)+(rg.uniform(0,6.5) if q<70 else 0);inst(sh,f'Shrub {q+1}','Trees',frame((x,y,(3.7-.62*max(0,y-28.9-.18*max(x,0)+.35*max(-x-3,0))) if q<70 else 4.),rg.uniform(0,6.28),rg.uniform(.45,.95) if q<70 else .42))
    for q in range(150):x=rg.uniform(-120,95);d=rg.uniform(1,16);inst(sh,f'Shore bush {q+1}','Trees',frame((x,shore_y(x)+d,float(np.interp(d,[0,4,8,14],[-.2,1.2,2.2,3.2]))),rg.uniform(0,6.28),rg.uniform(.7,1.7)))
    for _ in range(55):x=rg.uniform(-30,70);put(x,rg.uniform(9,26),rg.uniform(.45,.8),int(rg.choice([0,1,2,4,4,5])))
    c=coll('Library');bpy.context.view_layer.layer_collection.children['Library'].exclude=True
SKIN=(.22,.11,.06);CLOTH=[(.05,.09,.22),(.32,.06,.05),(.52,.50,.46),(.07,.16,.11),(.36,.25,.10),(.20,.22,.26),(.05,.05,.06)]
def person(m,p,ang,rg,sit=False,h=1.65):
    c=paint(f'cloth {int(rg.integers(7))}',CLOTH[int(rg.integers(7))],.8);c2=paint(f'lungi {int(rg.integers(4))}',[(.08,.09,.14),(.20,.13,.08),(.05,.05,.05),(.12,.16,.20)][int(rg.integers(4))],.85);s=paint('skin',SKIN,.55);hr=paint('hair',(.012,.010,.009),.5)
    f=Matrix.Translation(V(p))@Matrix.Rotation(ang,4,'Z');P=lambda x,y,z:f@V((x,y,z));b=0 if not sit else -.38
    if sit:
        for a in(-.1,.1):m.tube(P(a,0,.50),P(a,-.42,.52),.085,.07,c2,8);m.tube(P(a,-.42,.52),P(a*1.1,-.36,.08),.065,.05,c2,7)
    else:
        for a,q in((-.09,.12),(.09,-.12)):m.tube(P(a,0,.86),P(a,q,.04),.095,.06,c2,8)
    z=.86+b;m.tube(P(0,0,z),P(0,-.03,z+.50),.15,.19,c,10);m.ball(P(0,-.03,z+.50),.19,c,10,(1,.7,.5));m.tube(P(0,-.03,z+.52),P(0,-.04,z+.64),.05,.05,s,7);m.ball(P(0,-.05,z+.75),.105,s,10,(.9,1,1.15));m.ball(P(0,-.02,z+.80),.108,hr,10,(.95,1,.95))
    for a in(-1,1):m.tube(P(a*.20,-.03,z+.48),P(a*.24,-.16 if sit else .02,z+.22),.05,.042,c,7);m.tube(P(a*.24,-.16 if sit else .02,z+.22),P(a*.18,-.42 if sit else -.08,z+.12 if sit else z-.02),.038,.032,s,7)
def wheel(m,c,r,ax,mat):
    ax=V(ax).normalized();u=V((0,0,1));v=ax.cross(u);n=28;q=[V(c)+(u*math.cos(i*2*math.pi/n)+v*math.sin(i*2*math.pi/n))*r for i in range(n)]
    for i in range(n):m.beam(q[i],q[(i+1)%n],.035,.035,mat)
    for i in range(0,n,2):m.beam(c,q[i],.006,.006,paint('spoke',(.5,.5,.5),.3,.9))
def rickshaw(name,p,ang,rg):
    """front of the vehicle points along -y before turning"""
    tyre=paint('tyre',(.015,.015,.015),.8);fr=paint('rickshaw frame',(.05,.05,.06),.4,.6);hood=paint(f'hood {int(rg.integers(4))}',[(.42,.03,.03),(.03,.10,.36),(.30,.05,.16),(.04,.22,.18)][int(rg.integers(4))],.6,0,(.55,.42,.10),.9,9);seat=paint('seat',(.40,.05,.10),.6);m=Mesh()
    wheel(m,(0,-1.05,.34),.34,(1,0,0),tyre)
    for x in(-.44,.44):wheel(m,(x,.72,.36),.36,(1,0,0),tyre)
    B=lambda a,b,w=.04:m.beam(a,b,w,w,fr)
    B((0,-1.05,.34),(0,-.92,.92));B((0,-.90,.86),(0,-.30,.40));B((0,-.30,.40),(0,-.18,.88));B((0,-.90,.80),(0,-.18,.76));B((0,-.30,.40),(0,.72,.36));B((-.44,.72,.36),(.44,.72,.36));B((-.24,-.94,.98),(.24,-.94,.98));m.box((0,-.16,.92),(.20,.26,.07),tyre)
    m.box((0,.62,.58),(.88,.62,.12),fr);m.box((0,.70,.80),(.86,.46,.14),seat);m.box((0,.96,1.10),(.86,.09,.52),seat)
    k=9;arc=[(1.02*math.cos(a)*.62+.62,.86+1.02*math.sin(a)*.98) for a in np.linspace(-.12,2.15,k)]
    for (y0,z0),(y1,z1) in zip(arc,arc[1:]):m.add([(-.46,y0,z0),(.46,y0,z0),(.46,y1,z1),(-.46,y1,z1)],[(0,1,2,3)],hood)
    for x in(-.46,.46):m.add([(x,.62,.95)]+[(x,a,b) for a,b in arc],[tuple([0,i,i+1]) for i in range(1,k)],hood)
    person(m,(0,-.14,.42),0,rg,True)
    if rg.random()<.75:person(m,(-.02,.62,.38),0,rg,True)
    return m.obj(name,'Traffic',at=frame(p,ang))
def motorbike(name,p,ang,rg):
    m=Mesh();t=paint('tyre',(.015,.015,.015),.8);b=paint(f'bike {int(rg.integers(3))}',[(.40,.02,.02),(.02,.05,.25),(.02,.02,.025)][int(rg.integers(3))],.25,.3)
    for y in(-.65,.62):wheel(m,(0,y,.30),.30,(1,0,0),t);m.tube((-.05,y,.30),(.05,y,.30),.30,.30,t,18)
    m.beam((0,-.65,.30),(0,-.42,.92),.06,.06,t);m.ball((0,-.18,.80),.20,b,12,(.75,1.35,.75));m.box((0,.30,.78),(.24,.80,.10),t);m.box((0,-.02,.45),(.26,.46,.36),t);m.beam((-.34,-.44,1.0),(.34,-.44,1.0),.03,.03,t);m.ball((0,-.55,.88),.10,b,8)
    person(m,(0,.12,.36),0,rg,True);h=paint('helmet',(.03,.03,.035),.2);m.ball((0,.08,1.61),.145,h,12)
    return m.obj(name,'Traffic',at=frame(p,ang))
def traffic():
    rg=np.random.default_rng(21);a=math.atan2(BR.D.y,BR.D.x)+math.pi/2;z=BR.ZD-.03;n=0
    for t in(-15.6,-12.2,-8.4,-5.2,.8,9.5,19,33,47,55):
        n+=1;lane=-1.25 if n%2 else 1.1;go=a+(math.pi if lane<0 else 0)+rg.uniform(-.06,.06);p=BR.at(t+rg.uniform(-.4,.4),lane,z)
        (rickshaw if n%3!=2 else motorbike)(f'{"Rickshaw" if n%3!=2 else "Motorbike"} {n}',p,go,rg)
    m=Mesh()
    for t in(-10,-2.9,3.4,4.1,8,14,24,30,38,46,49,50,53,57,58):person(m,BR.at(t,rg.choice([-2.15,2.15])+rg.uniform(-.2,.2),z),rg.uniform(0,6.28),rg)
    m.obj('Walkers on the bridge','Traffic')
def boat(name,p,ang,L,rg,cover=True,crew=1,cabin=False):
    wood=paint('boat wood',(.045,.032,.022),.6,0,(.10,.07,.045),.7,2.5,.3);ins=paint('boat inside',(.13,.085,.05),.8,0,(.06,.04,.03),.7,3);n=22;m=Mesh();W=L*.115;vs=[]
    for i in range(n+1):
        u=-1+2*i/n;w=W*(1-abs(u)**2.6);sh=.34+.95*abs(u)**3.2;b=-.22+.55*abs(u)**3;x=u*L/2
        vs+=[(x,-w,sh),(x,-w*.62,b),(x,w*.62,b),(x,w,sh),(x,w*.86,sh),(x,w*.5,b+.10),(x,-w*.5,b+.10),(x,-w*.86,sh)]
    fs=[(i*8+k,(i+1)*8+k,(i+1)*8+(k+1)%8,i*8+(k+1)%8) for i in range(n) for k in range(8)];m.add(vs,fs,wood);m.add([(-L*.36,-W*.7,.24),(L*.36,-W*.7,.24),(L*.36,W*.7,.24),(-L*.36,W*.7,.24)],[(0,1,2,3)],ins)
    if cover:
        cv=paint('boat cover',(.035,.040,.050),.7,0,(.10,.09,.08),.6,4,.3);k=12;x0,x1=-L*.13,L*.16;pr=[(W*1.02*math.cos(q),.36+1.12*math.sin(q)) for q in np.linspace(0,math.pi,k)];seg=8
        for s in range(seg):
            a,b=x0+(x1-x0)*s/seg,x0+(x1-x0)*(s+1)/seg;r=1+.02*(s%2)
            for (y0,z0),(y1,z1) in zip(pr,pr[1:]):m.add([(a,y0*r,z0*r),(b,y0*r,z0*r),(b,y1*r,z1*r),(a,y1*r,z1*r)],[(0,1,2,3)],cv)
    if cabin:
        w=paint('launch white',(.66,.66,.62),.6,0,(.35,.28,.2),.6,1.5);bl=paint('launch blue',(.05,.20,.36),.5);m.box((0,0,1.15),(L*.52,W*1.6,1.5),w);m.box((0,0,1.98),(L*.58,W*1.9,.10),bl)
        for x in np.linspace(-L*.22,L*.22,7):[m.box((x,s*W*.81,1.35),(L*.045,.04,.6),paint('window glass',(.02,.028,.035),.12)) for s in(-1,1)]
    for c in range(crew):x=L*(.33 if c==0 else -.30+.12*c);person(m,(x,0,.24),rg.uniform(1.2,1.9),rg,c>0)
    if crew:m.beam((L*.40,W*.3,1.5),(L*.52,W*2.4,-.2),.03,.03,ins)
    return m.obj(name,'Boats',at=frame(p,ang))
def far_hills():
    # the Meghalaya hills, and the green horizon in front of them
    rg=np.random.default_rng(2);g=paint('far trees',(.05,.10,.03),.95,0,(.03,.065,.02),.9,.03);h=paint('hills',(.09,.14,.13),1.)
    for nm,y,amp,base,mt,st in(('Tree line',1050,7,9,g,9),('Meghalaya hills',5000,120,60,h,60)):
        xs=np.arange(-4200,4200,st);z=np.zeros(len(xs))
        for k in range(1,7):z+=np.sin(xs*.0011*k*(9 if y<2000 else 1)*1.7+rg.uniform(0,6))/k
        z=base+amp*(z-z.min())/(np.ptp(z))*rg.uniform(.85,1.15,len(xs) if y<2000 else 1);vs=[]
        for x,q in zip(xs,z):vs+=[(x,y,-5),(x,y+8,q)]
        m=Mesh();m.add(vs,[(2*i,2*i+2,2*i+3,2*i+1) for i in range(len(xs)-1)],mt);m.obj(nm,'Ground',True)
def boats():
    rg=np.random.default_rng(5)
    boat('Covered boat',ground(535,1385),-.12,7.6,rg);boat('Long boat west',ground(310,1360),.32,7.0,rg,False,3);boat('Long boat west 2',ground(180,1385),.18,6.0,rg,False,2);boat('Passenger boat',ground(1210,1180),-.22,5.2,rg,False,3);boat('Rowing boat',ground(255,972),-.2,5.6,rg,False,3);boat('Fishing boat',ground(520,945),.1,5,rg,False,2);boat('Distant boat',ground(232,886),0,5,rg,False,2);boat('Moored boat east',ground(1850,985),.15,8,rg,True,0);boat('Boat far east',ground(2330,1245),-.25,7,rg,False,2)
    for i,(x,y,L) in enumerate(((905,900,13),(735,880,12),(630,860,11),(480,842,12),(420,868,6),(810,886,8))):boat(f'Launch {i+1}',ground(x,y),rg.uniform(-.15,.2),L,rg,i>3,0,i<4)
    for i in range(5):boat(f'Far boat {i+1}',(rg.uniform(-120,-60),rg.uniform(190,290),0),rg.uniform(-.4,.4),6,rg,i%2==0,1)
def build():river();land();far_hills();fence();trees();city();traffic();boats()
