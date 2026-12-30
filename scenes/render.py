import os,sys,time;HERE=os.path.dirname(os.path.abspath(__file__));sys.path.insert(0,HERE)
import kit;from kit import *
import tower,bridge,world
def scene():
    kit.reset();kit._c.clear();tower.build();bridge.build();world.build();s=bpy.context.scene
    c=bpy.data.cameras.new('Camera');c.sensor_width=36;c.lens=36*world.F/2380;c.clip_end=6000;c.shift_y=-(773-650)/2380;o=bpy.data.objects.new('Camera',c);s.collection.objects.link(o);o.location=(0,0,world.EYE);o.rotation_euler=(math.pi/2,0,0);s.camera=o
    return s
SKY=dict( # colour of the sky from the horizon up, then clouds and glow around the Sun
 day=([(0,(.78,.90,1.02)),(.06,(.56,.77,1.02)),(.22,(.29,.47,.86)),(.60,(.12,.24,.58)),(1,(.05,.16,.50))],(1.28,1.25,1.22),(1.0,.86,.62)),
 sunset=([(0,(1.42,.78,.40)),(.05,(1.22,.74,.46)),(.16,(.80,.62,.54)),(.32,(.42,.50,.64)),(.60,(.18,.31,.56)),(1,(.10,.19,.42))],(1.75,1.02,.68),(3.4,1.6,.55)),
 night=([(0,(.105,.070,.060)),(.06,(.052,.050,.075)),(.22,(.018,.030,.070)),(.60,(.007,.014,.042)),(1,(.004,.009,.030))],(.060,.062,.090),(0,0,0)))
def light(s,look,elev,az,hour,clouds=.5):
    """az: 0 straight ahead, positive to the right"""
    night=look=='night';tower.set_time(hour);w=bpy.data.worlds.new('Sky');s.world=w;w.use_nodes=True;n=w.node_tree.nodes;l=w.node_tree.links;bg=n['Background'];e,a=math.radians(elev),math.radians(az);N=lambda t:n.new('ShaderNode'+t);ramp,cc,glow=SKY[look]
    def M(op,x,y=None):
        q=N('Math');q.operation=op
        for i_,v in enumerate((x,y)):
            if v is None:continue
            if isinstance(v,(int,float)):q.inputs[i_].default_value=v
            else:l.new(v,q.inputs[i_])
        return q.outputs[0]
    g=N('TexCoord');sp=N('SeparateXYZ');l.new(g.outputs['Generated'],sp.inputs[0]);z=sp.outputs[2]
    r=N('ValToRGB');r.color_ramp.interpolation='B_SPLINE' if False else 'EASE';el=r.color_ramp.elements;top=max(max(c) for _,c in ramp)
    for i_,(p,c) in enumerate(ramp):
        q=el[i_] if i_<2 else el.new(p);q.position=p;q.color=(*[v/top for v in c],1)
    l.new(z,r.inputs[0]);vm=N('VectorMath');vm.operation='SCALE';vm.inputs[3].default_value=top;l.new(r.outputs[0],vm.inputs[0]);base=vm.outputs[0]
    sd=V((math.sin(a)*math.cos(e),math.cos(a)*math.cos(e),math.sin(e)));dt=N('VectorMath');dt.operation='DOT_PRODUCT';l.new(g.outputs['Generated'],dt.inputs[0]);dt.inputs[1].default_value=sd;dp=M('MAXIMUM',dt.outputs['Value'],0.);gl=M('ADD',M('MULTIPLY',M('POWER',dp,5.),.22),M('MULTIPLY',M('POWER',dp,60.),.9))
    gs=N('VectorMath');gs.operation='SCALE';gs.inputs[0].default_value=glow;l.new(gl,gs.inputs[3]);ad=N('VectorMath');l.new(base,ad.inputs[0]);l.new(gs.outputs[0],ad.inputs[1]);base=ad.outputs[0]
    # clouds lie on a flat layer overhead, so they shrink toward the horizon like real ones
    mz=M('ADD',M('MAXIMUM',z,.0),.09);cm=N('CombineXYZ');l.new(M('DIVIDE',sp.outputs[0],mz),cm.inputs[0]);l.new(M('DIVIDE',sp.outputs[1],mz),cm.inputs[1]);cm.inputs[2].default_value=3.3
    def cloud(off):
        v=N('VectorMath');l.new(cm.outputs[0],v.inputs[0]);v.inputs[1].default_value=(sd.x*off,sd.y*off,0);nz=N('TexNoise');nz.inputs['Scale'].default_value=.95;nz.inputs['Detail'].default_value=11;nz.inputs['Roughness'].default_value=.55;nz.inputs['Distortion'].default_value=.25;l.new(v.outputs[0],nz.inputs['Vector']);return nz.outputs[0]
    d0,d1=cloud(0),cloud(.16);mr=N('MapRange');mr.interpolation_type='SMOOTHSTEP';mr.inputs[1].default_value=.66-.24*clouds;mr.inputs[2].default_value=.84-.24*clouds;l.new(d0,mr.inputs[0]);fd=N('MapRange');fd.inputs[1].default_value=.015;fd.inputs[2].default_value=.12;l.new(z,fd.inputs[0]);al=M('MULTIPLY',mr.outputs[0],fd.outputs[0])
    # thicker toward the Sun means this side is in shade
    sh=N('MapRange');sh.inputs[1].default_value=-.05;sh.inputs[2].default_value=.09;sh.inputs[3].default_value=1.12;sh.inputs[4].default_value=.62;l.new(M('SUBTRACT',d1,d0),sh.inputs[0]);cs=N('VectorMath');cs.operation='SCALE';cs.inputs[0].default_value=cc;l.new(sh.outputs[0],cs.inputs[3])
    mx=N('Mix');mx.data_type='RGBA';l.new(M('MULTIPLY',al,.94),mx.inputs[0]);l.new(base,mx.inputs[6]);l.new(cs.outputs[0],mx.inputs[7]);l.new(mx.outputs[2],bg.inputs[0]);bg.inputs[1].default_value={'day':.80,'sunset':.62,'night':1.}[look]
    L=bpy.data.lights.new('Sun','SUN');L.angle=.010;L.energy=dict(day=5.6,sunset=8.2,night=.42)[look];L.color=dict(day=(1,.92,.78),sunset=(1,.58,.28),night=(.58,.72,1))[look];o=bpy.data.objects.new('Sun',L);s.collection.objects.link(o);o.rotation_euler=(-sd).to_track_quat('-Z','Y').to_euler()
    em=lambda nm,p:nm in kit._c and setattr(kit._c[nm].node_tree.nodes['Principled BSDF'].inputs['Emission Strength'],'default_value',p)
    on=dict(day=0,sunset=.16,night=1)[look]
    for q,p in enumerate((1.5,1.8,1.7,1.3)):em(f'window lit {q}',p*on)
    for q in range(6):em(f'shop board {q}',.9*on)
    em('dial glass',(.40 if night else .55)*on)
    if on:
        lm=paint('lamp',(1,.8,.5),.5,emit=(1,.58,.24),power=30.*on);m=Mesh();P=lambda nm,p,en,col,size=.2:(lambda q:(setattr(q,'energy',en*on),setattr(q,'color',col),setattr(q,'shadow_soft_size',size),(lambda x:(setattr(x,'location',p),coll('Lights').objects.link(x)))(bpy.data.objects.new(nm,q))))(bpy.data.lights.new(nm,'POINT'))
        for t in np.arange(-16,60,8.4):
            p=bridge.at(t,-bridge.W/2,bridge.ZD+3.1);m.ball(p,.12,lm,10);m.beam(bridge.at(t,-bridge.W/2,bridge.ZD),p,.06,.06,tower.DARK());P('Bridge lamp',p-V((0,0,.25)),620,(1,.60,.27))
        rg=np.random.default_rng(6)
        for x in np.arange(-88,74,13.):
            p=V((x,world.shore_y(x)+9.5,7.4));m.ball(p,.17,lm,8);m.beam(p-V((0,0,4.6)),p,.08,.08,tower.DARK());P('Shore lamp',p-V((0,0,.3)),900,(1,.60,.27))
        for nm in('Covered boat','Passenger boat','Long boat west','Rowing boat','Moored boat east'):
            p=bpy.data.objects[nm].matrix_world@V((.9,0,1.05));m.ball(p,.075,lm,8);P('Boat lantern',p+V((0,-.25,.1)),46,(1,.55,.22),.08)
        for x in(-19,-12.5,-6,10.5,16.5,23):p=V((x,25.2+.18*max(x,0)-.35*max(-x-3,0),6.3));m.ball(p,.11,lm,8);m.beam(p-V((0,0,2.2)),p,.06,.06,tower.DARK());P('Garden lamp',p-V((0,0,.2)),170,(1,.62,.30))
        m.obj('Lamps','Lights')
        for p,t,en in(((-4.5,14.5,8.2),(3.2,22.6,13.8),3000),((13.0,18.5,8.2),(6.2,23.6,13.8),2300),((0.,13.0,16.),(4.6,22.8,18.6),2300),((3.,11.5,14.),(4.,20.,8.6),900)):
            q=bpy.data.lights.new('Tower light','SPOT');q.energy=en*on;q.color=(1,.77,.50);q.spot_size=1.15;q.spot_blend=1.;q.shadow_soft_size=.6;x=bpy.data.objects.new('Tower light',q);x.location=p;x.rotation_euler=(V(t)-V(p)).to_track_quat('-Z','Y').to_euler();coll('Lights').objects.link(x)
def render(s,out,w,spp,look):
    s.render.engine='CYCLES';c=s.cycles;c.device='CPU';c.samples=spp;c.use_adaptive_sampling=True;c.adaptive_threshold=.02;c.use_denoising=True;c.denoiser='OPENIMAGEDENOISE';c.max_bounces=5;c.transparent_max_bounces=4;c.caustics_reflective=c.caustics_refractive=False;c.sample_clamp_indirect=3
    vl=s.view_layers[0];vl.use_pass_z=True;vl.use_pass_object_index=True;[setattr(o,'pass_index',i+1) for i,c_ in enumerate(('Clock','Traffic','Boats','Tower','Bridge','City','Trees','Water','Ground','Lights')) for o in bpy.data.collections.get(c_,type('E',(),{'objects':[]})).objects];vl.use_pass_diffuse_color=True;vl.use_pass_normal=True;vl.use_pass_cryptomatte_object=True
    r=s.render;r.resolution_x=w;r.resolution_y=int(w*1546/2380);r.resolution_percentage=100;im=r.image_settings
    try:im.media_type='MULTI_LAYER_IMAGE'
    except Exception:pass
    im.file_format='OPEN_EXR_MULTILAYER';im.color_depth='16';r.filepath=out+'.exr';t=time.time();bpy.ops.render.render(write_still=True);print('RENDER',out,round(time.time()-t),'s',flush=True);develop(out,look)
LOOK=dict( # exposure, haze colour, haze amount, shadow tint, highlight tint, contrast, vibrance
 day=dict(ev=1.22,haze=(.74,.83,.95),amt=.95,lo=(.99,1.0,1.03),hi=(1.03,1.0,.955),con=1.05,vib=.04,glow=.10,vig=.09),
 sunset=dict(ev=1.26,haze=(.84,.50,.34),amt=.80,lo=(.90,.97,1.18),hi=(1.03,1.0,.95),con=1.08,vib=.08,glow=.20,vig=.24),
 night=dict(ev=1.75,haze=(.070,.056,.062),amt=.8,lo=(.88,.97,1.20),hi=(1.05,1.0,.90),con=1.05,vib=.06,glow=.55,vig=.26))
def develop(out,look):
    """haze by true distance, glow, film curve, split toning, vibrance, clarity"""
    import OpenImageIO as oi,cv2
    p=LOOK[look];ch={};n=0;cnt=oi.ImageBuf(out+'.exr').nsubimages
    while n<cnt:
        q=oi.ImageBuf(out+'.exr',n,0);px=q.get_pixels(oi.FLOAT)
        for i,k in enumerate(q.spec().channelnames):ch[k]=px[...,i]
        n+=1
    f=lambda e:next(v for k,v in ch.items() if k.endswith(e));C=np.dstack([f('Combined.R'),f('Combined.G'),f('Combined.B')]).astype('f4');z=f('Depth.Z').astype('f4');H,W=z.shape;h=W/1000;G=lambda x,s:cv2.GaussianBlur(x,(0,0),s);sky=(z>9e4).astype('f4')
    if look=='night':
        # stars and the Moon, only where the sky is really open
        rg=np.random.default_rng(5);st=np.zeros((H,W,3),'f4');m=int(900);ys=(rg.random(m)**1.35*H*.40).astype(int);xs=(rg.random(m)*W).astype(int);mg=rg.pareto(2.2,m)*.05+.03;tint=np.array([[.8,.9,1.2],[1,1,1],[1.2,1,.8]])[rg.integers(0,3,m)];st[ys,xs]=np.minimum(mg,.9)[:,None]*tint;st=G(st,.55*h)*2.2*h;open_=np.clip(1-(C.mean(2)-.012)/.05,0,1)
        C+=st*(sky*open_)[...,None];Y,X=np.mgrid[0:H,0:W].astype('f4');mx,my,r=W*.255,H*.150,W*.0165;dd=np.hypot(X-mx,Y-my);disc=np.clip((r-dd)/(.8*h)+.5,0,1);n_=G(rg.random((H,W)).astype('f4'),r*.20);n_=(n_-n_.mean())/n_.std();lim=np.sqrt(np.clip(1-(dd/r)**2,0,1));body=(.80+.075*n_)*(.72+.28*lim);C=C*(1-disc*sky)[...,None]+(disc*sky*body*.62)[...,None]*np.array([1,.96,.86],'f4');C+=(sky*(.060*np.exp(-dd/(W*.030))+.030*np.exp(-dd/(W*.11))))[...,None]*np.array([.75,.88,1.15],'f4')
    k=np.where(z<9e4,1-np.exp(-np.maximum(z-34,0)/1300*p['amt']),0); k=np.maximum(k,cv2.dilate(k.astype('f4'),np.ones((5,5)))*sky*cv2.dilate(1-sky,np.ones((3,3))))[...,None];C=C*(1-k)+np.array(p['haze'],'f4')*k
    C*=p['ev'];b=np.minimum(np.maximum(C-.85,0),5);C=C+p['glow']*(.55*G(b,3*h)+.32*G(b,11*h)+.22*G(b,38*h))
    x=C*.80;x=(x*(2.51*x+.03))/(x*(2.43*x+.59)+.14);x=np.where(x<=.0031308,12.92*x,1.055*np.maximum(x,1e-9)**(1/2.4)-.055).clip(0,1).astype('f4')
    L=x@np.array([.25,.62,.13],'f4');x+=(.20*(L-G(L,16*h))*(1-np.abs(2*L-1)))[...,None]                      # clarity in the middle tones
    x=np.clip((x-.5)*p['con']+.5+.012,0,1);L=(x@np.array([.25,.62,.13],'f4'))[...,None];x=x*(np.array(p['lo'])*(1-L)+np.array(p['hi'])*L)
    s=(x.max(2)-x.min(2))[...,None];x=L+(x-L)*(1+p['vib']*(1-s))
    hsv=cv2.cvtColor(np.clip(x,0,1).astype('f4'),cv2.COLOR_RGB2HSV);hh=hsv[...,0];gr=np.exp(-((hh-105)/38)**2);hsv[...,0]=hh-9*gr*(look!='night');hsv[...,1]=np.clip(hsv[...,1]*(1+.14*gr),0,1);x=cv2.cvtColor(hsv,cv2.COLOR_HSV2RGB)
    Y,X=np.mgrid[0:H,0:W];v=1-p['vig']*np.clip(((X/W-.55)**2*1.5+(Y/H-.48)**2*1.6)*1.5,0,1);x=x*v[...,None].astype('f4');x=x+.45*(x-G(x,.9*h));x+=np.random.default_rng(1).normal(0,.0035,(H,W,1)) # fine grain stops banding in the sky
    ix=next((v for k,v in ch.items() if 'Index' in k),None);ix is not None and cv2.imwrite(out+'_id.png',np.round(ix).astype('u1'));cv2.imwrite(out+'.png',(np.clip(x,0,1)*255+.5).astype('u1')[...,::-1]);return ch
if __name__=='__main__':
    w,spp=int(sys.argv[2]),int(sys.argv[3])
    for k in sys.argv[1].split(','):
        s=scene();bevel(['Near approach','Main truss','Far approach','Top bracing','Pier','Deck girders'],.022);bevel(['Tower shaft','Shaft windows','Garden fence'],.010);print(len(bpy.data.objects),'objects',flush=True)
        light(s,k,*dict(day=(38,-112,10.15,.52),sunset=(10,84,16.75,.72),night=(34,-120,20.6,.34))[k])
        if k=='day' and w>1600:bpy.ops.wm.save_as_mainfile(filepath=os.path.join(HERE,'ali-amjad.blend'),compress=True)
        render(s,'/tmp/'+k,w,spp,k)
