"""A Sreemangal tea garden: every bush, shade tree and picker is placed in 3D."""
import os,sys;HERE=os.path.dirname(os.path.abspath(__file__));sys.path.insert(0,HERE)
from render import *
rg=np.random.default_rng(11)
# hillocks: centre, radius, height
MOUND=[(-46,78,34,15),(30,66,30,11.5),(84,104,40,18),(-104,120,46,19),(6,142,46,16),(66,190,60,22),(-60,196,58,21),(-150,215,70,26),(150,190,64,26),(12,262,80,27),(-14,9,20,3.0),(26,14,20,2.2)]
LAKE=(-12,-900,17,9.)      # a small garden lake in the hollow
def H(x,y):
    x=np.asarray(x,float);y=np.asarray(y,float);h=np.zeros(np.broadcast(x,y).shape)
    for a,b,r,k in MOUND:h=np.maximum(h,k*np.exp(-(((x-a)/r)**2+((y-b)/r)**2)*1.15))+.18*k*np.exp(-(((x-a)/r)**2+((y-b)/r)**2)*.7)
    a,b,rx,ry=LAKE;q=((x-a)/rx)**2+((y-b)/ry)**2;h=h*np.clip((q-.75)/1.6,0,1)**.8-1.1*np.clip(1.25-q,0,1);return h+.25*np.sin(x*.13)*np.cos(y*.11)
EYE_Z=float(H(0,-2))+5.4
# red-earth path: from our feet, down the hollow, round the lake, up the far hill
PW=np.array([(5.5,-2),(5.2,6),(3.6,14),(4.6,24),(8.2,34),(9.0,46),(5.5,58),(4.5,70),(9.5,82),(13.0,94),(11.5,106),(4,117),(-3,127),(-2,138),(5,149),(14,158),(17,170)],float)
from scipy.interpolate import CubicSpline
_t=np.r_[0,np.cumsum(np.hypot(*np.diff(PW,axis=0).T))];_s=np.linspace(0,_t[-1],900);PATH=np.c_[CubicSpline(_t,PW[:,0])(_s),CubicSpline(_t,PW[:,1])(_s)]
from scipy.spatial import cKDTree;PT=cKDTree(PATH);pw=lambda y:1.0+.0*y
def ground():
    earth=paint('red earth',(.27,.115,.050),.95,0,(.13,.075,.035),.9,.9,.5);soil=paint('soil',(.10,.075,.035),.95,0,(.045,.07,.018),.95,.6,.4);water=None
    ys=np.r_[np.arange(-8,40,.45),np.arange(40,130,1.1),np.arange(130,330,3)];xs=np.r_[np.arange(-240,-60,4),np.arange(-60,60,.9),np.arange(60,240,4)];X,Y=np.meshgrid(xs,ys);Z=H(X,Y)+rg.normal(0,.02,X.shape);n=len(xs)
    d,_=PT.query(np.c_[X.ravel(),Y.ravel()]);d=d.reshape(X.shape);Z-=.16*np.exp(-(d/1.1)**2)
    vs=np.c_[X.ravel(),Y.ravel(),Z.ravel()];m=Mesh();m.v=[tuple(v) for v in vs];a,b=m.mat(soil),m.mat(earth)
    for j in range(len(ys)-1):
        for i in range(n-1):k=j*n+i;m.f.append((k,k+1,k+n+1,k+n));m.m.append(b if d[j,i]<1.25+.25*math.sin(j*.7) else a)
    m.obj('Garden ground','Ground',True)
    q=Mesh();import world;w=bpy.data.materials.new('lake');w.use_nodes=True;p=w.node_tree.nodes['Principled BSDF'];p.inputs['Base Color'].default_value=(.045,.065,.035,1);p.inputs['Roughness'].default_value=.06;nz=w.node_tree.nodes.new('ShaderNodeTexNoise');nz.inputs['Scale'].default_value=9;bp=w.node_tree.nodes.new('ShaderNodeBump');bp.inputs['Strength'].default_value=.12;w.node_tree.links.new(nz.outputs[0],bp.inputs['Height']);w.node_tree.links.new(bp.outputs[0],p.inputs['Normal'])
    a,b,rx,ry=LAKE;q.add([(a-rx*1.5,b-ry*1.6,-.35),(a+rx*1.5,b-ry*1.6,-.35),(a+rx*1.5,b+ry*1.6,-.35),(a-rx*1.5,b+ry*1.6,-.35)],[(0,1,2,3)],w);q.obj('Garden lake','Water')
    pad=paint('lily pad',(.06,.15,.03),.4,0,(.10,.14,.03),.6,3);m=Mesh()
    for _ in range(150):
        t=rg.uniform(0,6.28);r=rg.uniform(.45,.98);x,y=a+rx*.86*r*math.cos(t),b+ry*.86*r*math.sin(t);s=rg.uniform(.22,.5);m.add([(x+s*math.cos(i*.5),y+s*math.sin(i*.5),-.33) for i in range(12)],[tuple(range(12))],pad)
    m.obj('Lily pads','Ground')
def tea_bush(name,seed,leaves,size):
    """flat-topped by years of plucking: fresh light tips over dark leaves and bare stems"""
    r=np.random.default_rng(seed);dk=paint('tea dark',(.030,.082,.013),.42,0,(.012,.040,.008),.7,3,vary=.2,thin=.18);tip=paint('tea tips',(.170,.300,.028),.45,0,(.105,.215,.022),.7,2,vary=.18,thin=.4);wood=paint('tea wood',(.10,.075,.05),.9);m=Mesh()
    for _ in range(7):a=r.uniform(0,6.28);m.tube((0,0,-.1),(.36*math.cos(a),.36*math.sin(a),.52),.022,.010,wood,5,False)
    # body, so there is no seeing through it
    k=14;pr=[(.40,.22),(.60,.42),(.66,.62),(.60,.74),(.34,.79),(.001,.80)];vs=[];fs=[]
    for R_,z in pr:
        for i in range(k):a=i*2*math.pi/k;q=1+.07*math.sin(3*a+seed);vs.append((R_*q*math.cos(a)*.94,R_*q*math.sin(a)*.94,z-.03))
    for j in range(len(pr)-1):
        for i in range(k):fs.append((j*k+i,j*k+(i+1)%k,(j+1)*k+(i+1)%k,(j+1)*k+i))
    m.add(vs,fs,dk)
    for _ in range(leaves):
        top=r.random()<.66;a=r.uniform(0,6.28)
        if top:R_=.66*math.sqrt(r.random());p=np.array([R_*math.cos(a),R_*math.sin(a),.79-.10*(R_/.66)**4+r.normal(0,.018)]);nrm=np.array([.45*math.cos(a)*(R_/.66)**3+r.normal(0,.45),.45*math.sin(a)*(R_/.66)**3+r.normal(0,.45),1.])
        else:z=r.uniform(.22,.74);R_=float(np.interp(z,[.22,.42,.62,.74],[.42,.62,.68,.62]));p=np.array([R_*math.cos(a),R_*math.sin(a),z]);nrm=np.array([math.cos(a),math.sin(a),r.uniform(0,.9)])+r.normal(0,.35,3)
        nrm/=np.linalg.norm(nrm);u=np.cross(nrm,r.normal(size=3));u/=np.linalg.norm(u);v=np.cross(nrm,u);s=size*r.uniform(.7,1.25)
        m.add([p-u*s*.5,p-v*s*.20+nrm*s*.05,p+u*s*.55,p+v*s*.20+nrm*s*.05],[(0,1,2,3)],tip if (top and r.random()<.62) else dk)
    return m.obj(name,'Tower')
def tea():
    pts=[]
    act=lambda x,y:np.array([k*np.exp(-(((x-a)/r)**2+((y-b)/r)**2)*1.15) for a,b,r,k in MOUND]).argmax(0)
    for i,(a,b,r,k) in enumerate(MOUND):
        row=0;R_=1.0
        while R_<r*1.75:
            row+=1
            n=max(3,int(2*math.pi*R_/1.13));t=np.arange(n)*2*math.pi/n+row*.37;x=a+R_*np.cos(t)+rg.normal(0,.05,n);y=b+R_*np.sin(t)+rg.normal(0,.05,n);w=act(x,y)==i;pts.append(np.c_[x[w],y[w]]);R_+=1.30 if row%9 else 2.3     # a picking lane every ninth row
    P=np.concatenate(pts)
    # fill the seams where two hills' rows meet
    k0=cKDTree(P);gx,gy=np.meshgrid(np.arange(-60,60,1.1),np.arange(1,130,1.1));Q=np.c_[gx.ravel(),gy.ravel()]+rg.normal(0,.12,(gx.size,2));Q=Q[k0.query(Q)[0]>1.02];keep=[]
    if len(Q):
        kt=cKDTree(Q);used=np.zeros(len(Q),bool)
        for i in range(len(Q)):
            if not used[i]:keep.append(i);used[kt.query_ball_point(Q[i],1.05)]=True
        P=np.r_[P,Q[keep]]
    y=P[:,1];x=P[:,0];d,_=PT.query(P);a,b,rx,ry=LAKE;q=((x-a)/rx)**2+((y-b)/ry)**2
    P=P[(d>1.55)&(q>1.75)&(y>1.2)&(y<250)&(np.abs(x)<18+y*.86)];print('tea bushes',len(P))
    dist=np.hypot(P[:,0],P[:,1])
    for nm,lo,hi,lv,sz,kinds in(('near',0,26,5200,.062,3),('mid',26,75,1100,.12,3),('far',75,300,170,.27,2)):
        S=P[(dist>=lo)&(dist<hi)];pick=rg.integers(0,kinds,len(S))
        for kd in range(kinds):
            q=S[pick==kd];n=len(q);z=H(q[:,0],q[:,1]);e=.4;gx=(H(q[:,0]+e,q[:,1])-H(q[:,0]-e,q[:,1]))/(2*e);gy=(H(q[:,0],q[:,1]+e)-H(q[:,0],q[:,1]-e))/(2*e);vs=[];fs=[]
            for i in range(n):
                s=rg.uniform(.90,1.10)*.5;t=rg.uniform(0,6.28);c_,s_=math.cos(t),math.sin(t)
                for u,v in((-s,-s),(s,-s),(s,s),(-s,s)):X=u*c_-v*s_;Y=u*s_+v*c_;vs.append((q[i,0]+X,q[i,1]+Y,z[i]-.05+(gx[i]*X+gy[i]*Y)*.75))
                fs.append((4*i,4*i+1,4*i+2,4*i+3))
            me=bpy.data.meshes.new(f'tea {nm} {kd}');me.from_pydata(vs,[],fs);me.update();o=bpy.data.objects.new(f'Tea rows {nm} {kd+1}',me);coll('Tower').objects.link(o);o.instance_type='FACES';o.use_instance_faces_scale=True;o.show_instancer_for_render=False;b_=tea_bush(f'Tea bush {nm} {kd+1}',kd*7+lo+3,lv,sz);b_.parent=o
def shade_tree(name,seed,h):
    """tall, thin, high feathery crown, like the koroi trees planted over tea"""
    r=np.random.default_rng(seed);bark=paint('koroi bark',(.21,.185,.15),.9,0,(.09,.08,.06),.8,5,.4,streak=3);lf=paint('koroi leaves',(.060,.130,.024),.5,0,(.040,.095,.018),.7,1.2,vary=.2,thin=.45);m=Mesh();p=V((0,0,-.4));bend=r.normal(0,.035,2);n=12;trunk=[p]
    for i in range(n):q=p+V((bend[0]*h/n*2+r.normal(0,.05),bend[1]*h/n*2+r.normal(0,.05),(h*.80)/n));m.tube(p,q,.19*(1-i/n*.62)*h/14,.19*(1-(i+1)/n*.62)*h/14,bark,9,False);p=q;trunk.append(p)
    ends=[]
    for i in range(13):
        k=int(r.integers(6,n+1));o=trunk[k];a=i*2.4+r.normal(0,.3);L=h*r.uniform(.16,.30)*(1.15-.4*(k-6)/6);up=r.uniform(.35,.95);c=o
        for j in range(5):e=c+V((math.cos(a)*L/5,math.sin(a)*L/5,up*L/5*(1.2-.18*j)));m.tube(c,e,.055*(1-j*.17)*h/14,.055*(1-(j+1)*.17)*h/14,bark,6,False);c=e;a+=r.normal(0,.22);j>1 and ends.append(c)
        ends.append(c)
    for e in ends:
        for _ in range(120):
            d=r.normal(size=3)*np.array([.95,.95,.30])*h/14*.72;q=np.array(e)+d+np.array([0,0,.15]);a=r.uniform(0,6.28);u=np.array([math.cos(a),math.sin(a),r.normal(0,.25)]);v=np.array([-u[1],u[0],r.normal(0,.2)]);s=r.uniform(.12,.27)
            m.add([q-u*s,q-v*s*.22,q+u*s,q+v*s*.22],[(0,1,2,3)],lf)
    return m.obj(name,'Library')
def trees():
    lib=[shade_tree(f'Koroi {i}',30+i,h) for i,h in enumerate((13,15,11.5,16))]+[world.leaf_tree('Forest tree a',1,12,5.6,(.030,.080,.016)),world.leaf_tree('Forest tree b',2,14,5.0,(.040,.095,.020)),world.leaf_tree('Forest tree c',4,10,5.4,(.026,.070,.014))];k=0
    def put(x,y,s,w):
        nonlocal k;k+=1;inst(lib[w],f'Shade tree {k}' if w<4 else f'Forest {k}','Trees',frame((x,y,float(H(x,y))),rg.uniform(0,6.28),s))
    for x,y,s,w in((-11.5,19,1.0,1),(14.5,27,1.05,0),(-20.5,36,1.,3),(24,44,1.,2)):put(x,y,s,w)
    a,b,rx,ry=LAKE
    for gy in np.arange(50,250,12.5):
        for gx in np.arange(-190,190,12.5):
            x,y=gx+rg.normal(0,2.4)+(gy*.5)%12,gy+rg.normal(0,2.4)
            if abs(x)<16+y*.84 and PT.query((x,y))[0]>2.5 and ((x-a)/rx)**2+((y-b)/ry)**2>2.2 and rg.random()<.72:put(x,y,rg.uniform(.72,1.05),int(rg.integers(0,4)))
    for _ in range(1500):
        y=rg.uniform(235,330);x=rg.uniform(-300,300);put(x,y,rg.uniform(.75,1.35),int(rg.integers(4,7)))
    bpy.context.view_layer.layer_collection.children['Library'].exclude=True
def hills():
    r=np.random.default_rng(5);fm=paint('forest hills',(.035,.075,.025),1.,0,(.020,.048,.016),.9,.05);bm=paint('blue hills',(.07,.11,.10),1.)
    for nm,y,b,a,st,mt in(('Lawachara forest hills',620,20,34,4,fm),('Far hills',1500,40,75,14,bm)):
        xs=np.arange(-y*1.1,y*1.1,st);z=sum(np.sin(xs*k*7/y+r.uniform(0,6.3))/k for k in range(1,8));z=b+a*(z-z.min())/np.ptp(z)+(r.normal(0,1.6,len(xs)) if y<1000 else 0);vs=[]
        for x,q in zip(xs,z):vs+=[(x,y,-10),(x,y+40,q)]
        m=Mesh();m.add(vs,[(2*i,2*i+2,2*i+3,2*i+1) for i in range(len(xs)-1)],mt);m.obj(nm,'Ground',True)
SARI=[(.50,.06,.05),(.55,.24,.03),(.08,.20,.42),(.46,.05,.20),(.10,.32,.16),(.58,.42,.06),(.30,.08,.34)]
def picker(i,x,y,ang,c):
    """a tea worker: sari, blouse, cloth band over the head holding the leaf sack behind"""
    s=paint(f'sari {c%7}',SARI[c%7],.75,0,tuple(v*.6 for v in SARI[c%7]),.6,9);b=paint(f'blouse {(c+3)%7}',SARI[(c+3)%7],.8);sk=paint('skin',world.SKIN,.55);bag=paint('leaf sack',(.52,.47,.36),.9,0,(.30,.26,.18),.6,8);gr=paint('plucked leaf',(.10,.21,.03),.6);m=Mesh();P=lambda a,b_,z:(a,b_,z)
    m.tube(P(0,0,0),P(0,0,.55),.24,.20,s,14);m.tube(P(0,0,.55),P(0,-.02,.98),.20,.16,s,14);m.tube(P(0,-.02,.98),P(0,-.10,1.30),.155,.17,b,12);m.beam(P(.13,.05,.95),P(-.12,-.18,1.36),.20,.05,s);m.ball(P(0,-.10,1.30),.17,b,12,(1,.75,.5));m.tube(P(0,-.11,1.32),P(0,-.15,1.44),.05,.048,sk,8);m.ball(P(0,-.17,1.53),.10,sk,12,(.92,1,1.15));m.ball(P(0,-.145,1.565),.118,s,12,(1,1.05,1.05))
    for a in(-1,1):m.tube(P(a*.18,-.10,1.28),P(a*.27,-.30,1.03),.050,.042,b,8);m.tube(P(a*.27,-.30,1.03),P(a*.13,-.55,.93),.038,.030,sk,8);m.ball(P(a*.12,-.58,.93),.040,sk,7)
    m.ball(P(0,.24,.98),.25,bag,14,(1,.72,1.25));m.ball(P(0,.22,1.24),.17,gr,10,(1.1,.8,.5));m.beam(P(.12,.12,1.25),P(.05,-.20,1.62),.03,.012,bag);m.beam(P(-.12,.12,1.25),P(-.05,-.20,1.62),.03,.012,bag)
    m.obj(f'Tea picker {i}','Traffic',at=frame((x,y,float(H(x,y))),ang))
def people():
    for i,(x,y,a) in enumerate(((-4.2,12.6,.5),(-6.4,14.4,-.4),(-2.6,17.2,.2),(-8.6,19.8,.7),(12.4,31.0,2.4),(14.6,33.5,-.8),(-19,46,.3),(-22,49,-.5),(-15,51,.8),(26,57,.1),(29,60,1.),(23,62,-.3))):picker(i+1,x,y,a,i*3+1)
    r=np.random.default_rng(9);m=Mesh()
    for y in(39.,41.2,72.):j=np.argmin(np.abs(PATH[:,1]-y));world.person(m,(PATH[j,0]+r.uniform(-.4,.4),y,float(H(PATH[j,0],y))-.12),r.uniform(-.3,.3)+math.pi,r)
    m.obj('Walkers on the path','Traffic')
    # one long whitewashed tin-roof garden house far across the hollow
    w=paint('whitewash',(.60,.57,.50),.85,0,(.30,.25,.18),.8,1.2,streak=3);t=paint('old tin',(.30,.12,.07),.55,.3,(.16,.09,.06),.8,1.5);dk=paint('dark window',(.03,.03,.03),.4)
    for nm,x,y,a,L in(('Garden house',41,118,.35,15),('Worker cottage 1',-34,128,-.3,8),('Worker cottage 2',-44,131,-.2,7)):
        m=Mesh();m.box((0,0,1.3),(L,5,3.6),w);m.add([(-L/2-.7,-3.9,2.9),(L/2+.7,-3.9,2.9),(L/2+.2,0,4.9),(-L/2-.2,0,4.9)],[(0,1,2,3)],t);m.add([(-L/2-.7,3.9,2.9),(L/2+.7,3.9,2.9),(L/2+.2,0,4.9),(-L/2-.2,0,4.9)],[(0,1,2,3)],t)
        for u in np.arange(-L/2+1.3,L/2-.6,2.4):m.box((u,-2.52,1.5),(.9,.06,1.3),dk)
        for u in np.linspace(-L/2,L/2,max(3,int(L/3))):m.beam((u,-3.6,0),(u,-3.6,2.95),.12,.12,w)
        m.obj(nm,'City',at=frame((x,y,float(H(x,y))),a))
def scene_s():
    kit.reset();kit._c.clear();ground();tea();trees();hills();people();s=bpy.context.scene;c=bpy.data.cameras.new('Camera');c.sensor_width=36;c.lens=27;c.clip_end=6000;o=bpy.data.objects.new('Camera',c);s.collection.objects.link(o);o.location=(0,-2.5,EYE_Z);c.shift_y=.030;o.rotation_euler=(math.pi/2,0,0);s.camera=o;return s
if __name__=='__main__':
    w,spp=int(sys.argv[1]),int(sys.argv[2]);t=time.time();s=scene_s();print('built',round(time.time()-t),flush=True);light(s,'day',30,-64,8.6,.45)
    if w>1600:bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE,'sreemangal.blend'),compress=True)
    render(s,'/tmp/sree',w,spp,'day')
